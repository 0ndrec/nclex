//! Text search finds what a plain left-to-right scan finds (S-2.1, S-2.2), for
//! generated text: the fast byte search must not lose or invent an occurrence.

use nclex::dialect::Dialect;
use nclex::lex::LineKind;
use nclex::program::Program;
use nclex::query::Query;
use proptest::prelude::*;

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
}
