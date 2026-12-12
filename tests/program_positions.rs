//! Source positions, spans in the source and the token at an offset (program
//! specification, section 6; query specification, S-2.6).

use nclex::dialect::Dialect;
use nclex::program::{ColumnUnit, Position, Program};
use nclex::query::Query;

const UNITS: [ColumnUnit; 3] = [ColumnUnit::Bytes, ColumnUnit::Chars, ColumnUnit::Utf16];

fn program(source: &str) -> Program {
    Program::new(source, Dialect::fanuc_mill()).unwrap()
}

const fn at(line: usize, column: usize) -> Position {
    Position { line, column }
}

/// The corpus, and texts at the edges of line splitting and of the units.
fn sources() -> Vec<String> {
    let mut sources: Vec<String> = [
        "",
        "\n",
        "\r\n",
        "\r",
        "\n\n",
        "\r\r\n\n",
        "\n\r",
        "M30",
        "M30\n",
        "G0 X1\r\nG1 Y2\rG2 Z3\nM30",
        "(\u{e9}\u{4e2d}\u{1f600})X1\r\n(e\u{301})\r",
        "\u{1f600}\u{1f600}\n\u{4e2d}",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    for name in [
        "5axis_ac", "broken", "endings", "macro_b", "pocket", "turn_g71",
    ] {
        let path = format!("{}/corpus/{name}.nc", env!("CARGO_MANIFEST_DIR"));
        sources.push(String::from_utf8(std::fs::read(path).unwrap()).unwrap());
    }
    sources
}

/// The position of every offset `0..=len`, found as an editor does: walking the
/// characters, starting a line after each `\r\n`, `\n` or `\r`.
fn model(source: &str, unit: ColumnUnit) -> Vec<Option<Position>> {
    let mut positions = vec![None; source.len() + 1];
    let (mut line, mut column) = (0, 0);
    let mut chars = source.char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        positions[offset] = Some(at(line, column));
        if c == '\r' && chars.peek().is_some_and(|&(_, next)| next == '\n') {
            chars.next();
        }
        if c == '\r' || c == '\n' {
            line += 1;
            column = 0;
        } else {
            column += match unit {
                ColumnUnit::Bytes => c.len_utf8(),
                ColumnUnit::Chars => 1,
                ColumnUnit::Utf16 => c.len_utf16(),
            };
        }
    }
    positions[source.len()] = Some(at(line, column));
    positions
}

#[test]
fn p6_1_lines_are_counted_as_editors_count_them() {
    let source = "A1\r\nB2\nC3";
    let program = program(source);
    let found: Vec<_> = (0..=source.len())
        .map(|offset| program.position(offset, ColumnUnit::Chars))
        .collect();
    assert_eq!(
        found,
        [
            Some(at(0, 0)), // A
            Some(at(0, 1)), // 1
            Some(at(0, 2)), // \r
            None,           // \n
            Some(at(1, 0)), // B
            Some(at(1, 1)), // 2
            Some(at(1, 2)), // \n
            Some(at(2, 0)), // C
            Some(at(2, 1)), // 3
            Some(at(2, 2)), // the end of the text
        ]
    );
}

#[test]
fn p6_1_a_final_terminator_starts_a_position_line() {
    // "A\n" is one line of the program (L-1.2), and two lines for an editor.
    let program = program("A\n");
    assert_eq!(program.line_count(), 1);
    assert_eq!(program.position(1, ColumnUnit::Chars), Some(at(0, 1)));
    assert_eq!(program.position(2, ColumnUnit::Chars), Some(at(1, 0)));
    assert_eq!(
        program.offset(Position { line: 1, column: 0 }, ColumnUnit::Chars),
        Some(2)
    );

    let blank = self::program("\n\n");
    assert_eq!(blank.line_count(), 2);
    assert_eq!(blank.position(2, ColumnUnit::Utf16), Some(at(2, 0)));

    let empty = self::program("");
    assert_eq!(empty.position(0, ColumnUnit::Utf16), Some(at(0, 0)));
    assert_eq!(
        empty.offset(Position { line: 0, column: 0 }, ColumnUnit::Utf16),
        Some(0)
    );
}

#[test]
fn p6_2_columns_in_bytes_characters_and_utf16_units() {
    // ( é 中 😀 ) take 1+2+3+4+1 bytes, 5 characters, 1+1+1+2+1 UTF-16 units.
    let source = "(\u{e9}\u{4e2d}\u{1f600})X1";
    let program = program(source);
    let end = source.find('X').unwrap();
    assert_eq!(end, 11);
    let columns: Vec<_> = UNITS
        .iter()
        .map(|&unit| program.position(end, unit).map(|p| p.column))
        .collect();
    assert_eq!(columns, [Some(11), Some(5), Some(6)]);
    for (unit, column) in UNITS.into_iter().zip([11, 5, 6]) {
        assert_eq!(
            program.offset(Position { line: 0, column }, unit),
            Some(end)
        );
    }
}

#[test]
fn p6_2_a_character_is_a_scalar_value() {
    // A letter and a combining accent are two characters, and two UTF-16 units.
    let program = program("(e\u{301})");
    assert_eq!(program.position(4, ColumnUnit::Chars), Some(at(0, 3)));
    assert_eq!(program.position(4, ColumnUnit::Utf16), Some(at(0, 3)));
    assert_eq!(program.position(4, ColumnUnit::Bytes), Some(at(0, 4)));
}

#[test]
fn p6_3_offsets_without_a_position() {
    let program = program("(\u{e9})\r\nX1");
    for unit in UNITS {
        // Past the end.
        assert_eq!(program.position(8, unit), Some(at(1, 2)));
        assert_eq!(program.position(9, unit), None);
        assert_eq!(program.position(usize::MAX, unit), None);
        // Inside é.
        assert_eq!(program.position(2, unit), None);
        // Between \r and \n.
        assert_eq!(program.position(5, unit), None);
        // The start of the terminator is the end of the content.
        assert_eq!(program.position(4, unit).map(|p| p.line), Some(0));
    }
    assert_eq!(program.position(4, ColumnUnit::Bytes), Some(at(0, 4)));
    assert_eq!(program.position(4, ColumnUnit::Chars), Some(at(0, 3)));
}

#[test]
fn p6_3_positions_are_those_of_an_editor() {
    for source in sources() {
        let program = program(&source);
        for unit in UNITS {
            let expected = model(&source, unit);
            for (offset, position) in expected.iter().enumerate() {
                assert_eq!(
                    program.position(offset, unit),
                    *position,
                    "{source:?} offset {offset} {unit:?}"
                );
            }
            assert_eq!(program.position(source.len() + 1, unit), None);
        }
    }
}

#[test]
fn p6_4_offset_is_the_inverse_of_position() {
    for source in sources() {
        let program = program(&source);
        for unit in UNITS {
            for offset in 0..=source.len() {
                if let Some(position) = program.position(offset, unit) {
                    assert_eq!(
                        program.offset(position, unit),
                        Some(offset),
                        "{source:?} {position:?} {unit:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn p6_4_a_column_past_the_content_is_its_end() {
    let program = program("G0 X1\r\nM30\n");
    for unit in UNITS {
        for column in [5, 6, 7, 100, usize::MAX] {
            assert_eq!(program.offset(Position { line: 0, column }, unit), Some(5));
        }
        assert_eq!(
            program.offset(Position { line: 1, column: 9 }, unit),
            Some(10)
        );
        // The empty position line after the final terminator.
        assert_eq!(
            program.offset(Position { line: 2, column: 3 }, unit),
            Some(11)
        );
    }
}

#[test]
fn p6_4_positions_without_an_offset() {
    let source = "(\u{e9}\u{1f600})\nX1";
    let program = program(source);
    for unit in UNITS {
        // Past the last position line.
        assert_eq!(program.offset(Position { line: 2, column: 0 }, unit), None);
        assert_eq!(
            program.offset(
                Position {
                    line: usize::MAX,
                    column: 0
                },
                unit
            ),
            None
        );
    }
    assert_eq!(
        self::program("A\n").offset(Position { line: 2, column: 0 }, ColumnUnit::Chars),
        None
    );
    assert_eq!(
        self::program("A").offset(Position { line: 1, column: 0 }, ColumnUnit::Chars),
        None
    );
    // Inside é, in bytes.
    assert_eq!(
        program.offset(Position { line: 0, column: 2 }, ColumnUnit::Bytes),
        None
    );
    // Between the two UTF-16 units of 😀.
    assert_eq!(
        program.offset(Position { line: 0, column: 3 }, ColumnUnit::Utf16),
        None
    );
    assert_eq!(
        program.offset(Position { line: 0, column: 4 }, ColumnUnit::Utf16),
        Some(7)
    );
    // The same column in characters is past 😀.
    assert_eq!(
        program.offset(Position { line: 0, column: 3 }, ColumnUnit::Chars),
        Some(7)
    );
}

#[test]
fn p6_5_token_spans_in_the_source() {
    for source in sources() {
        let program = program(&source);
        for line in program.lines() {
            for token in line.tokens() {
                assert_eq!(&source[line.source_span(token.span())], token.text());
            }
        }
    }
    let program = program("M30\nG0 X1");
    let line = program.line(1).unwrap();
    let x = line.tokens().nth(2).unwrap();
    assert_eq!((x.span(), line.source_span(x.span())), (3..5, 7..9));
}

#[test]
fn s2_6_match_spans_in_the_source() {
    let program = program("G0 X1\nG1 X2 F100\n");
    let spans: Vec<_> = Query::word('X')
        .find(program.lines())
        .map(|m| (m.span(), m.source_span()))
        .collect();
    assert_eq!(spans, [(3..5, 3..5), (3..5, 9..11)]);
    for source in sources() {
        let program = self::program(&source);
        for found in Query::text("x").find(program.lines()) {
            assert_eq!(&program.source()[found.source_span()], found.text());
        }
    }
}

#[test]
fn p6_6_the_token_at_an_offset() {
    let source = "G0 X1\r\nM30";
    let program = program(source);
    let found: Vec<_> = (0..=source.len() + 1)
        .map(|offset| {
            program
                .token_at(offset)
                .map(|(line, token)| (line.index(), token.text()))
        })
        .collect();
    assert_eq!(
        found,
        [
            Some((0, "G0")),
            Some((0, "G0")),
            Some((0, " ")),
            Some((0, "X1")),
            Some((0, "X1")),
            None, // \r: the end of the content
            None, // \n
            Some((1, "M30")),
            Some((1, "M30")),
            Some((1, "M30")),
            None, // the end of the text
            None,
        ]
    );
}

#[test]
fn p6_6_the_token_at_every_offset() {
    for source in sources() {
        let program = program(&source);
        for offset in 0..=source.len() + 1 {
            let expected = program.lines().find_map(|line| {
                line.tokens()
                    .find(|token| line.source_span(token.span()).contains(&offset))
                    .map(|token| (line.index(), token.span()))
            });
            let found = program
                .token_at(offset)
                .map(|(line, token)| (line.index(), token.span()));
            assert_eq!(found, expected, "{source:?} offset {offset}");
        }
    }
    // A byte inside a character belongs to its token.
    let comment = program("(\u{e9})");
    assert_eq!(comment.token_at(2).map(|(_, t)| t.text()), Some("(\u{e9})"));
}

#[test]
fn p6_positions_are_plain_values() {
    fn plain<T: Copy + Send + Sync + Eq + core::hash::Hash + core::fmt::Debug + 'static>() {}
    plain::<Position>();
    plain::<ColumnUnit>();
    assert_eq!(Position::default(), Position { line: 0, column: 0 });
}

/// Text dense in terminators and in characters of every UTF-8 and UTF-16
/// length, or any text at all.
fn texts() -> impl proptest::strategy::Strategy<Value = String> {
    use proptest::prelude::*;
    prop_oneof![
        3 => "[GX1 ()\\r\\n\u{e9}\u{301}\u{4e2d}\u{1f600}]{0,60}",
        1 => any::<String>(),
    ]
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(500))]

    /// Every offset has the position an editor gives it, `offset` takes every
    /// position back (P-6.3, P-6.4), and the token at an offset is the one
    /// whose span contains it (P-6.6).
    #[test]
    fn positions_offsets_and_tokens_agree_with_a_model(text in texts()) {
        let program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
        for unit in UNITS {
            for (offset, position) in model(&text, unit).into_iter().enumerate() {
                proptest::prop_assert_eq!(program.position(offset, unit), position);
                if let Some(position) = position {
                    proptest::prop_assert_eq!(program.offset(position, unit), Some(offset));
                }
            }
        }
        for offset in 0..=text.len() {
            let found = program.token_at(offset).map(|(line, token)| line.source_span(token.span()));
            let expected = program.lines().find_map(|line| {
                line.tokens()
                    .map(|token| line.source_span(token.span()))
                    .find(|span| span.contains(&offset))
            });
            proptest::prop_assert_eq!(found, expected);
        }
    }
}
