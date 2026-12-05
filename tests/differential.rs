//! Differential test against the nctab reference tokeniser (goal G5).
//!
//! `tests/differential/reference.jsonl` holds the reference's lines, tokens and
//! line facts for the corpus and for generated programs; `generate.py` next to
//! it writes the file, and CI checks that it matches the pinned nctab release.

use nclex::dialect::Dialect;
use nclex::lex::{DiagnosticCode, LineFacts, Token, TokenKind, Value, tokens};
use nclex::number::Decimal;
use nclex::text::{Encoding, decode, lines};
use serde_json::Value as Json;

/// One reference token: kind, text, address, value.
fn reference_token(json: &Json) -> (String, String, Option<String>, Option<String>) {
    let field = |i: usize| json[i].as_str().map(str::to_owned);
    (field(0).unwrap(), field(1).unwrap(), field(2), field(3))
}

/// Whether an nclex token is the same as a reference token.
fn same(
    token: &Token<'_>,
    (kind, text, address, value): &(String, String, Option<String>, Option<String>),
) -> bool {
    if token.text() != text {
        return false;
    }
    match token.kind() {
        TokenKind::Word {
            address: a,
            value: v,
        } => {
            kind == "word"
                && address.as_deref() == Some(a.encode_utf8(&mut [0; 4]))
                && match (v, value.as_deref()) {
                    (Value::Number(n), Some(written)) => written
                        .parse::<Decimal>()
                        .is_ok_and(|r| (r.mantissa(), r.scale()) == (n.mantissa(), n.scale())),
                    (Value::Expression(e), Some(written)) => e == written,
                    // Deviation L-5.2: the reference has no digit limit.
                    (Value::OutOfRange(digits), Some(written)) => plain(digits) == plain(written),
                    _ => false,
                }
        }
        TokenKind::Space => kind == "space",
        TokenKind::Comment => kind == "comment",
        TokenKind::Skip => kind == "skip",
        TokenKind::Delimiter => kind == "percent",
        TokenKind::Macro => kind == "macro",
        TokenKind::Other => kind == "other",
        _ => false,
    }
}

/// A number as Python's `format(Decimal(text), "f")` writes it: no `+`, no
/// leading zeros.
fn plain(number: &str) -> String {
    let (sign, digits) = match number.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", number.strip_prefix('+').unwrap_or(number)),
    };
    let (integer, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let integer = match integer.trim_start_matches('0') {
        "" => "0",
        trimmed => trimmed,
    };
    if fraction.is_empty() {
        format!("{sign}{integer}")
    } else {
        format!("{sign}{integer}.{fraction}")
    }
}

#[test]
fn nclex_agrees_with_the_reference() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/differential/reference.jsonl"
    );
    let reference = std::fs::read_to_string(path).unwrap();
    let mut checked_lines = 0;
    let mut mismatches = Vec::new();
    for record in reference
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
    {
        let dialect = Dialect::built_in(record["dialect"].as_str().unwrap()).unwrap();
        let text = record["text"].as_str().unwrap();
        let expected = record["lines"].as_array().unwrap();
        let actual: Vec<_> = lines(text).collect();
        if actual.len() != expected.len() {
            mismatches.push(format!(
                "{text:?}: {} lines, reference {}",
                actual.len(),
                expected.len()
            ));
            continue;
        }
        for (line, reference_line) in actual.iter().zip(expected) {
            checked_lines += 1;
            let content = reference_line[0].as_str().unwrap();
            let terminator = reference_line[1].as_str().unwrap();
            let reference_tokens: Vec<_> = reference_line[2]
                .as_array()
                .unwrap()
                .iter()
                .map(reference_token)
                .collect();
            let reference_codes: Vec<_> = reference_line[3]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap())
                .collect();
            let ours: Vec<_> = tokens(line.content(), &dialect).collect();
            // Deviation L-5.2: the reference reports no `number-out-of-range`.
            let codes: Vec<_> = ours
                .iter()
                .filter_map(Token::diagnostic)
                .map(|d| d.code())
                .filter(|&code| code != DiagnosticCode::NumberOutOfRange)
                .map(DiagnosticCode::as_str)
                .collect();
            let facts = LineFacts::of(ours.iter().copied(), &dialect);
            let ours_facts = (
                facts.kind().as_str(),
                facts.block_number().map(|n| n.to_string()),
                facts.is_skipped(),
            );
            let reference_facts = &reference_line[4];
            let reference_facts = (
                reference_facts[0].as_str().unwrap(),
                reference_facts[1].as_str().map(str::to_owned),
                reference_facts[2].as_bool().unwrap(),
            );
            let agrees = (line.content(), line.terminator()) == (content, terminator)
                && ours.len() == reference_tokens.len()
                && ours.iter().zip(&reference_tokens).all(|(t, r)| same(t, r))
                && codes == reference_codes
                && ours_facts == reference_facts;
            if !agrees {
                mismatches.push(format!(
                    "{} {content:?}\n  nclex:     {ours:?} {codes:?} {ours_facts:?}\n  reference: {reference_tokens:?} {reference_codes:?} {reference_facts:?}",
                    dialect.name()
                ));
            }
        }
    }
    assert!(checked_lines > 3000, "only {checked_lines} reference lines");
    assert!(
        mismatches.is_empty(),
        "{} of {checked_lines} lines differ from the reference; first ones:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// `text::decode` decodes as the reference's `decode_bytes` does (R-1).
#[test]
fn decoding_agrees_with_the_reference() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/differential/decoding.jsonl"
    );
    let reference = std::fs::read_to_string(path).unwrap();
    let mut checked = 0;
    for record in reference
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
    {
        let hex = record["bytes"].as_str().unwrap();
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let decoded = decode(&bytes);
        let encoding = match decoded.encoding() {
            Encoding::Utf8 => "utf8",
            Encoding::Cp1251 => "cp1251",
            Encoding::Latin1 => "latin1",
            other => panic!("{other:?}"),
        };
        assert_eq!(
            (decoded.text(), encoding, decoded.had_bom()),
            (
                record["text"].as_str().unwrap(),
                record["encoding"].as_str().unwrap(),
                record["bom"].as_bool().unwrap()
            ),
            "bytes {hex}"
        );
        checked += 1;
    }
    assert!(checked > 250, "only {checked} decodings");
}
