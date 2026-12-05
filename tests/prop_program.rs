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

/// Texts to insert: short runs dense in terminators, or any program text.
fn inserts() -> impl Strategy<Value = String> {
    prop_oneof![
        2 => "[\\r\\nX1 (;]{0,6}",
        1 => programs(),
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

    /// A chain of edits leaves the program a fresh build of the edited text
    /// would give (P-5.3), and each change keeps the lines outside it (P-5.4).
    #[test]
    fn edits_agree_with_a_fresh_build(
        text in programs(),
        dialect in dialects(),
        edits in prop::collection::vec(
            (any::<prop::sample::Index>(), any::<prop::sample::Index>(), any::<bool>(), inserts()),
            1..6,
        ),
    ) {
        let mut program = Program::new(text.as_str(), dialect.clone()).unwrap();
        let mut expected = text;
        for (a, b, at_line_start, insert) in edits {
            let boundaries: Vec<usize> =
                (0..=expected.len()).filter(|&i| expected.is_char_boundary(i)).collect();
            let (a, b) = (*a.get(&boundaries), *b.get(&boundaries));
            let mut range = a.min(b)..a.max(b);
            // Edits at line starts are where terminators join and split.
            if at_line_start {
                range.start = program.line_at(range.start).unwrap().start();
            }
            let before: Vec<String> = program.lines().map(|line| line.text().to_owned()).collect();

            let change = program.replace(range.clone(), &insert).unwrap();
            expected.replace_range(range, &insert);

            let (old, new) = (change.old_lines(), change.new_lines());
            prop_assert_eq!(old.start, new.start);
            for (index, text) in before.iter().enumerate().take(old.start) {
                prop_assert_eq!(program.line(index).unwrap().text(), text.as_str());
            }
            for (offset, text) in before.iter().skip(old.end).enumerate() {
                prop_assert_eq!(program.line(new.end + offset).unwrap().text(), text.as_str());
            }
        }
        let fresh = Program::new(expected.as_str(), dialect).unwrap();
        prop_assert_eq!(program.source(), fresh.source());
        prop_assert_eq!(program.line_count(), fresh.line_count());
        prop_assert_eq!(program.token_count(), fresh.token_count());
        for (line, reference) in program.lines().zip(fresh.lines()) {
            prop_assert_eq!(line.span(), reference.span());
            let actual: Vec<Token<'_>> = line.tokens().collect();
            let expected: Vec<Token<'_>> = reference.tokens().collect();
            prop_assert_eq!(actual, expected);
        }
    }
}
