//! Text search finds what a plain left-to-right scan finds (S-2.1, S-2.2), for
//! generated text: the fast byte search must not lose or invent an occurrence.
//! A query over a range of lines finds what the whole query finds in it
//! (S-1.1): skipping ahead never leaves the range. Tool loads are those that
//! the state of each line gives (S-3.5).

use std::ops::Range;

use nclex::dialect::Dialect;
use nclex::lex::LineKind;
use nclex::program::Program;
use nclex::query::{Query, motion_mode_lines, program_index};
use proptest::prelude::*;

/// Line and start of every match of `query` in `lines` of `program`.
fn matches(query: &Query, program: &Program, lines: Range<usize>) -> Vec<(usize, usize)> {
    query
        .find(program.lines_in(lines))
        .map(|m| (m.line().index(), m.span().start))
        .collect()
}

/// Letters in both cases, the bytes that differ from a letter or from each
/// other only in bit `0x20` (`@` and `` ` ``, `[` and `{`, `^` and `~`), and
/// non-ASCII text.
macro_rules! alphabet {
    () => {
        "[aAzZgG@`\\[{^~ 0-9();\u{e9}\u{c9}\u{4e2d}\\r\\n]"
    };
}

/// The occurrences of `literal` in `content`, without overlap, by plain
/// comparison.
fn plain_search(content: &str, literal: &str, exact: bool) -> Vec<usize> {
    let (hay, needle) = (content.as_bytes(), literal.as_bytes());
    let same = |a: &u8, b: &u8| {
        if exact {
            a == b
        } else {
            a.eq_ignore_ascii_case(b)
        }
    };
    let mut found = Vec::new();
    let mut at = 0;
    while !needle.is_empty() && at + needle.len() <= hay.len() {
        if hay[at..at + needle.len()]
            .iter()
            .zip(needle)
            .all(|(a, b)| same(a, b))
        {
            found.push(at);
            at += needle.len();
        } else {
            at += 1;
        }
    }
    found
}

proptest! {
    #[test]
    fn text_search_agrees_with_a_plain_scan(
        source in concat!(alphabet!(), "{0,200}"),
        literal in concat!(alphabet!(), "{1,3}"),
        exact in any::<bool>(),
    ) {
        let program = Program::new(source.as_str(), Dialect::fanuc_mill()).unwrap();
        let query = Query::text(literal.as_str()).case_sensitive(exact).in_comments(true);
        let found: Vec<_> = query
            .find(program.lines())
            .map(|m| (m.line().index(), m.span().start))
            .collect();
        let expected: Vec<_> = program
            .lines()
            .filter(|line| line.facts().kind() != LineKind::Blank)
            .flat_map(|line| {
                plain_search(line.content(), &literal, exact)
                    .into_iter()
                    .map(move |start| (line.index(), start))
            })
            .collect();
        prop_assert_eq!(found, expected);
    }

    #[test]
    fn a_range_finds_what_the_whole_query_finds_in_it(
        source in "[GgXxT0-9 ;()\\r\\n\u{e9}]{0,300}",
        literal in "[GgXx0-9 (\\r]{1,2}",
        exact in any::<bool>(),
        first in 0usize..40,
        len in 0usize..40,
    ) {
        let program = Program::new(source.as_str(), Dialect::fanuc_mill()).unwrap();
        let range = first..first + len;
        let inside = |line: usize| range.contains(&line);
        let queries = [
            Query::text(literal.as_str()).case_sensitive(exact),
            Query::text(literal.as_str()).in_comments(true),
            Query::word('X'),
            Query::word('g').min("1".parse().unwrap()),
        ];
        for query in &queries {
            let whole: Vec<_> = matches(query, &program, 0..usize::MAX)
                .into_iter()
                .filter(|&(line, _)| inside(line))
                .collect();
            prop_assert_eq!(matches(query, &program, range.clone()), whole, "{:?}", query);
        }
        let whole: Vec<_> = motion_mode_lines(program.lines())
            .map(|l| l.index())
            .filter(|&line| inside(line))
            .collect();
        let ranged: Vec<_> = motion_mode_lines(program.lines_in(range.clone()))
            .map(|l| l.index())
            .collect();
        prop_assert_eq!(ranged, whole);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// The program index lists the lines whose first `O` word has an integer
    /// value, and finds the first line of each number (S-3.4), as a plain
    /// scan of the tokens does.
    #[test]
    fn the_program_index_is_a_scan_of_first_o_words(
        text in "(O[0-9]{1,3}(\\.[05])?|o#1|O|G1|X2|N3|\\(O9\\)|%|[ \r\n]){0,40}",
        first in 0_usize..12,
        len in 0_usize..12,
    ) {
        use nclex::lex::{TokenKind, Value};
        let program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
        let range = first..first + len;
        let expected: Vec<(usize, i64)> = program
            .lines_in(range.clone())
            .filter_map(|line| {
                let value = line.tokens().find_map(|token| match token.kind() {
                    TokenKind::Word { address: 'O', value } => Some(value),
                    _ => None,
                })?;
                match value {
                    Value::Number(number) => Some((line.index(), number.to_i64()?)),
                    _ => None,
                }
            })
            .collect();
        let index = program_index(program.lines_in(range));
        let found: Vec<(usize, i64)> =
            index.starts().iter().map(|s| (s.line().index(), s.number())).collect();
        prop_assert_eq!(&found, &expected);
        for number in -1..1000 {
            let first = expected.iter().find(|&&(_, n)| n == number).map(|&(line, _)| line);
            prop_assert_eq!(index.get(number).map(|line| line.index()), first);
        }
    }
}

/// Tool loads against the state: the tool of a load is the state's tool after
/// its line (S-3.5, M-2.5), read by a walk that knows nothing of the query.
#[cfg(feature = "state")]
mod loads {
    use nclex::dialect::{Code, Dialect, WordRole};
    use nclex::lex::{LineKind, TokenKind, Value};
    use nclex::modal::Effect;
    use nclex::program::Program;
    use nclex::query::tool_loads;
    use nclex::state::states;
    use proptest::prelude::*;

    /// Mills with `M6`, `M16` or `G106`, lathes with and without offset
    /// digits, and dialects whose tool word is missing or another letter.
    fn dialect(which: usize) -> Dialect {
        let change = || Code::new().with_effect(Effect::ToolChange).unwrap();
        let six = || "6".parse().unwrap();
        match which {
            0 => Dialect::fanuc_mill(),
            1 => Dialect::haas_mill(),
            2 => Dialect::fanuc_turn(),
            3 => Dialect::fanuc_turn().with_tool_offset_digits(2).unwrap(),
            4 => Dialect::new("shop")
                .unwrap()
                .with_code('M', six(), Code::new())
                .and_then(|d| d.with_code('G', "106".parse().unwrap(), change()))
                .unwrap(),
            5 => Dialect::fanuc_mill()
                .with_address(WordRole::Tool, None)
                .unwrap(),
            6 => Dialect::fanuc_turn()
                .with_address(WordRole::Tool, None)
                .unwrap(),
            _ => Dialect::fanuc_mill()
                .with_address(WordRole::Tool, 'Q')
                .unwrap(),
        }
    }

    /// Whether `value` is a code of `address` with the effect `tool-change`.
    fn changes(dialect: &Dialect, address: char, value: Value<'_>) -> bool {
        let Value::Number(number) = value else {
            return false;
        };
        number
            .to_i64()
            .and_then(|code| u16::try_from(code).ok())
            .is_some_and(|code| dialect.effects(address, code).contains(Effect::ToolChange))
    }

    /// The loads of S-3.5, line by line, from a walk of the states.
    fn reference(program: &Program) -> Vec<(usize, Option<i64>)> {
        let dialect = program.dialect();
        let by_code = dialect
            .codes()
            .any(|(_, _, code)| code.effects().contains(Effect::ToolChange));
        let tool = dialect.address(WordRole::Tool);
        let mut walk = states(program);
        let mut last = None;
        let mut found = Vec::new();
        while let Some(line) = walk.advance() {
            let kind = line.facts().kind();
            if matches!(kind, LineKind::Blank | LineKind::Comment | LineKind::Header) {
                continue;
            }
            let mut words = line.tokens().filter_map(|token| match token.kind() {
                TokenKind::Word { address, value } => Some((address.to_ascii_uppercase(), value)),
                _ => None,
            });
            let loads = if by_code {
                words.any(|(address, value)| {
                    matches!(address, 'G' | 'M') && changes(dialect, address, value)
                })
            } else {
                words.any(|(address, _)| Some(address) == tool)
            };
            let selected = walk.state().tool();
            if loads && (selected.is_none() || selected != last) {
                last = selected;
                found.push((line.index(), selected));
            }
        }
        found
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        /// The loads of the whole program, and of a range of its lines,
        /// which are those of a program of these lines alone (S-3.5).
        #[test]
        fn tool_loads_are_those_of_the_state(
            text in "(T[0-9]{1,2}|T0[0-3]0[0-3]|T-1|T#1|T2\\.5|t1|q2|M6|M06|M6\\.0|m16|M16|M106|G106|G1|X2|\\(T3 M6\\)|%|/|O1|;T4 M6|[ \r\n]){0,40}",
            which in 0_usize..8,
            first in 0_usize..12,
            len in 0_usize..12,
        ) {
            let program = Program::new(text.as_str(), dialect(which)).unwrap();
            let found: Vec<_> = tool_loads(program.lines())
                .map(|load| (load.line().index(), load.tool()))
                .collect();
            prop_assert_eq!(&found, &reference(&program));

            let range = first..first + len;
            let part: String = program.lines_in(range.clone()).map(|line| line.text()).collect();
            let alone = Program::new(part, dialect(which)).unwrap();
            let expected: Vec<_> = reference(&alone)
                .into_iter()
                .map(|(line, tool)| (line + first, tool))
                .collect();
            let found: Vec<_> = tool_loads(program.lines_in(range))
                .map(|load| (load.line().index(), load.tool()))
                .collect();
            prop_assert_eq!(found, expected);
        }
    }
}
