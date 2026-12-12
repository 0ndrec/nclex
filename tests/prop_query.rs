//! Text search finds what a plain left-to-right scan finds (S-2.1, S-2.2), for
//! generated text: the fast byte search must not lose or invent an occurrence.
//! A query over a range of lines finds what the whole query finds in it
//! (S-1.1): skipping ahead never leaves the range.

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
