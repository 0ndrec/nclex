//! Properties over generated input: losslessness (G1), totality (G2), exact
//! values (G3) and line facts that agree with the tokens.

mod common;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use common::show;
use nclex::dialect::Dialect;
use nclex::lex::{LineFacts, LineKind, TokenKind, Value, tokens};
use nclex::number::Decimal;
use nclex::text::lines;
use proptest::prelude::*;

const MAX_MANTISSA: i64 = 999_999_999_999_999_999;

/// Variable names of which one starts another, and one is a word letter.
const NAMES: [&str; 4] = ["_OFSX", "_OFS", "X", "LOW_RNG"];

/// The built-in dialects, with and without variable names.
fn dialects() -> impl Strategy<Value = Dialect> {
    (
        prop::sample::select(Dialect::BUILT_IN.to_vec()),
        any::<bool>(),
    )
        .prop_map(|(name, named)| {
            let names = if named { &NAMES[..] } else { &[] };
            Dialect::built_in(name)
                .unwrap()
                .with_variable_names(names)
                .unwrap()
        })
}

/// Lines of the pieces that named variables are made of (L-4.6).
fn named() -> impl Strategy<Value = String> {
    let pieces = [
        "#_OFSX", "#_ofs", "#X", "#LOW_RNG", "#_ALM", "#A1", "#1", "#", "[", "[", "]", "]", "=",
        "=", " ", "\t", "X", "Y5.", "G0", "-", "1", "_", "(c)", ";", "/", "%", "\n", "IF", "GOTO",
        "WH",
    ];
    prop::collection::vec(prop::sample::select(pieces.to_vec()), 0..16)
        .prop_map(|pieces| pieces.concat())
}

/// Whether `text` starts with an assignment to a name in brackets, read from
/// L-4.6 by other means than the lexer's.
fn assigns_a_name(text: &str) -> bool {
    let spaces = [' ', '\t', '\u{b}', '\u{c}'];
    let in_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let after = || {
        let inside = text.strip_prefix('[')?.trim_start_matches(spaces);
        let name = inside.strip_prefix('#')?;
        let mut rest = name.trim_start_matches(in_name);
        if rest.len() == name.len() || name.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        if let Some(group) = rest.strip_prefix('[') {
            let (inner, after) = group.split_once(']')?;
            if inner.contains('[') {
                return None;
            }
            rest = after;
        }
        let closed = rest.trim_start_matches(spaces).strip_prefix(']')?;
        closed.trim_start_matches(spaces).strip_prefix('=')
    };
    after().is_some()
}

/// Text that exercises every lexical rule, or any text at all.
fn programs() -> impl Strategy<Value = String> {
    prop_oneof![
        2 => named(),
        3 => "[GXYZNMFDOIEWHLTgx#\\[\\]();/%=+\\-. 0-9\\t\\x0b\\x0c\\r\\n@\u{e9}\u{4e2d}\u{a0}]{0,80}",
        1 => any::<String>(),
    ]
}

fn decimals() -> impl Strategy<Value = Decimal> {
    (-MAX_MANTISSA..=MAX_MANTISSA, 0_u8..=18).prop_map(|(m, s)| Decimal::new(m, s).unwrap())
}

fn hash(value: Decimal) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// G1, L-1.3: lines and tokens join back to the input; tokens are non-empty
    /// and contiguous.
    #[test]
    fn lines_and_tokens_join_to_the_input(text in programs(), dialect in dialects()) {
        let mut rebuilt = String::new();
        for line in lines(&text) {
            prop_assert!(!line.content().contains(['\r', '\n']));
            let mut end = 0;
            for token in tokens(line.content(), &dialect) {
                prop_assert_eq!(token.span().start, end);
                prop_assert!(!token.text().is_empty());
                end = token.span().end;
                rebuilt.push_str(token.text());
            }
            prop_assert_eq!(end, line.content().len());
            rebuilt.push_str(line.terminator());
        }
        prop_assert_eq!(rebuilt, text);
    }

    /// G2: every `Other` token has a diagnostic, and diagnostics appear only on
    /// `Other` tokens, unclosed comments and numbers out of range.
    #[test]
    fn problems_are_always_reported(text in programs(), dialect in dialects()) {
        for line in lines(&text) {
            for token in tokens(line.content(), &dialect) {
                let expected = match token.kind() {
                    TokenKind::Other => true,
                    TokenKind::Comment => token.text().starts_with('(') && !token.text().ends_with(')'),
                    TokenKind::Word { value, .. } => matches!(value, Value::OutOfRange(_)),
                    _ => false,
                };
                prop_assert_eq!(token.diagnostic().is_some(), expected, "{:?}", token);
            }
        }
    }

    /// L-4.6: a token starts at `[` as a statement exactly when it assigns a
    /// name in brackets, whatever the dialect.
    #[test]
    fn a_bracket_starts_a_statement_only_for_a_name(text in named(), dialect in dialects()) {
        for line in lines(&text) {
            for token in tokens(line.content(), &dialect) {
                if token.text().starts_with('[') {
                    let rest = &line.content()[token.span().start..];
                    prop_assert_eq!(
                        token.kind() == TokenKind::Macro,
                        assigns_a_name(rest),
                        "{:?}",
                        rest
                    );
                }
            }
        }
    }

    /// L-4.6: `#` is `bad-macro` exactly when no number, bracket or given name
    /// follows it.
    #[test]
    fn a_bad_macro_has_no_given_name(text in named(), dialect in dialects()) {
        for line in lines(&text) {
            for token in tokens(line.content(), &dialect) {
                if token.text().starts_with('#') {
                    let rest = line.content()[token.span().start + 1..].to_ascii_uppercase();
                    let variable = rest.starts_with(|c: char| c.is_ascii_digit() || c == '[')
                        || dialect.variable_names().any(|name| rest.starts_with(name));
                    prop_assert_eq!(token.kind() == TokenKind::Macro, variable, "{:?}", rest);
                }
            }
        }
    }

    /// L-4.6, L-4.9: a line with given names is read as the same line with
    /// numbers in their place, token by token.
    #[test]
    fn a_given_name_is_read_as_a_number(
        parts in prop::collection::vec(
            (
                prop::sample::select(vec!["#_OFSX", "#_ofsx", "#_OFS", "#LOW_RNG"]),
                // Not a digit, `X` or `[`: they would belong to the variable.
                prop::sample::select(vec![
                    "", "=", " = ", "Y5.", "Z-", " ", "]", "+", "F", "(c)", ";", "=[1+", "/", "@",
                ]),
            ),
            1..6,
        ),
    ) {
        let dialect = Dialect::fanuc_mill().with_variable_names(NAMES).unwrap();
        let named: String = parts.iter().flat_map(|&(name, rest)| [name, rest]).collect();
        let numbered: String = parts.iter().flat_map(|&(_, rest)| ["#7", rest]).collect();
        // The longest first, as one name starts another.
        let numbers = |shown: String| {
            ["#_OFSX", "#_ofsx", "#_OFS", "#LOW_RNG"]
                .iter()
                .fold(shown, |shown, name| shown.replace(name, "#7"))
        };
        let read = |line: &str| -> Vec<_> {
            tokens(line, &dialect)
                .map(|token| (numbers(show(&token)), token.diagnostic().map(|d| d.code())))
                .collect()
        };
        prop_assert_eq!(read(&named), read(&numbered), "{:?}", named);
    }

    /// L-4.7: before a bracket `WH` is read as `WHILE`, token by token.
    #[test]
    fn wh_before_a_bracket_is_read_as_while(
        before in prop::sample::select(vec!["", "N10 ", "/", "G0", "X[#1]", "(c)"]),
        space in "[ \t]{0,2}",
        after in named(),
    ) {
        let dialect = Dialect::haas_mill();
        let read = |keyword: &str| -> Vec<_> {
            let line = format!("{before}{keyword}{space}[{after}").replace('\n', " ");
            tokens(&line, &dialect)
                .map(|token| (show(&token).replace(keyword, "~"), token.diagnostic().map(|d| d.code())))
                .collect()
        };
        // `after` may have a `WH` of its own.
        prop_assume!(!after.contains("WH"));
        prop_assert_eq!(read("WH"), read("WHILE"));
    }

    /// G3: a numeric word's value is exactly the number written after its letter.
    /// L-6.2, L-6.3: a line is blank exactly when it has only spaces, and
    /// skipped exactly when it has a skip token.
    #[test]
    fn line_facts_agree_with_the_tokens(text in programs(), dialect in dialects()) {
        for line in lines(&text) {
            let all: Vec<_> = tokens(line.content(), &dialect).collect();
            let facts = LineFacts::of(all.iter().copied(), &dialect);
            prop_assert_eq!(facts, nclex::lex::facts(line.content(), &dialect));
            prop_assert_eq!(
                facts.kind() == LineKind::Blank,
                all.iter().all(|t| matches!(t.kind(), TokenKind::Space))
            );
            prop_assert_eq!(
                facts.is_skipped(),
                all.iter().any(|t| matches!(t.kind(), TokenKind::Skip))
            );
        }
    }

    #[test]
    fn words_hold_their_written_value(text in programs(), dialect in dialects()) {
        for line in lines(&text) {
            for token in tokens(line.content(), &dialect) {
                if let TokenKind::Word { address, value: Value::Number(number) } = token.kind() {
                    let mut chars = token.text().chars();
                    let letter = chars.next().unwrap();
                    prop_assert_eq!(letter.to_ascii_uppercase(), address);
                    let written = chars.as_str().trim_start_matches([' ', '\t', '\u{b}', '\u{c}']);
                    let parsed: Decimal = written.parse().unwrap();
                    prop_assert_eq!((parsed.mantissa(), parsed.scale()), (number.mantissa(), number.scale()));
                }
            }
        }
    }

    /// L-5.3: printing and parsing a decimal gives the same mantissa and scale.
    #[test]
    fn decimals_round_trip_through_text(value in decimals()) {
        let back: Decimal = value.to_string().parse().unwrap();
        prop_assert_eq!((back.mantissa(), back.scale()), (value.mantissa(), value.scale()));
    }

    /// L-5.3: trailing fraction zeros change neither equality nor hash.
    #[test]
    fn trailing_zeros_keep_the_value(value in decimals(), extra in 1_u8..=18) {
        let Some(widened) = value
            .mantissa()
            .checked_mul(10_i64.pow(u32::from(extra)))
            .and_then(|m| Decimal::new(m, value.scale().checked_add(extra)?))
        else {
            return Ok(());
        };
        prop_assert_eq!(value, widened);
        prop_assert_eq!(hash(value), hash(widened));
    }

    /// Ordering agrees with the nearest floats wherever they differ.
    #[test]
    fn order_agrees_with_floats(a in decimals(), b in decimals()) {
        if a.to_f64() < b.to_f64() {
            prop_assert!(a < b);
        }
        prop_assert_eq!(a.cmp(&b), b.cmp(&a).reverse());
    }
}
