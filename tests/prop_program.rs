//! A program reports exactly the lines and tokens of lexing line by line
//! (program specification, P-2.1, P-2.3, P-3.1), for generated input.

use nclex::dialect::Dialect;
use nclex::lex::{Token, tokens};
use nclex::program::Program;
use nclex::text::lines;
use proptest::prelude::*;

fn dialects() -> impl Strategy<Value = Dialect> {
    prop::sample::select(Dialect::BUILT_IN.to_vec())
        .prop_map(|name| Dialect::built_in(name).unwrap())
}

/// Text that exercises every lexical rule, or any text at all.
fn programs() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => "[GXYZNMFDOIEWHLTgx#\\[\\]();/%=+\\-. 0-9\\t\\r\\n@\u{e9}\u{4e2d}]{0,200}",
        1 => any::<String>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn a_program_is_its_lines_and_tokens(text in programs(), dialect in dialects()) {
        let program = Program::new(text.as_str(), dialect.clone()).unwrap();
        prop_assert_eq!(program.line_count(), lines(&text).count());
        let mut total = 0;
        for (line, reference) in program.lines().zip(lines(&text)) {
            prop_assert_eq!(line.text(), reference.text());
            prop_assert_eq!(line.start(), reference.start());
            let expected: Vec<Token<'_>> = tokens(reference.content(), &dialect).collect();
            let actual: Vec<Token<'_>> = line.tokens().collect();
            prop_assert_eq!(&actual, &expected);
            total += expected.len();
        }
        prop_assert_eq!(program.token_count(), total);
    }

    #[test]
    fn every_offset_finds_its_line(text in programs()) {
        let program = Program::new(text.as_str(), Dialect::default()).unwrap();
        for offset in 0..=text.len() {
            let line = program.line_at(offset).unwrap();
            let span = line.span();
            prop_assert!(
                span.contains(&offset) || (offset == text.len() && span.end == offset),
                "offset {} in {:?}", offset, span
            );
        }
        prop_assert!(program.line_at(text.len() + 1).is_none());
    }
}
