//! Edits of a program (program specification, section 5).

use std::fmt::Write as _;
use std::ops::Range;

use nclex::dialect::Dialect;
use nclex::lex::Token;
use nclex::program::{Change, Program, ProgramErrorKind};

/// The program is indistinguishable from a fresh build of `source` (P-5.3).
#[track_caller]
fn assert_same(program: &Program, source: &str) {
    let fresh = Program::new(source, program.dialect().clone()).unwrap();
    assert_eq!(program.source(), source);
    assert_eq!(program.line_count(), fresh.line_count(), "{source:?}");
    assert_eq!(program.token_count(), fresh.token_count(), "{source:?}");
    for (line, expected) in program.lines().zip(fresh.lines()) {
        assert_eq!(line.text(), expected.text(), "{source:?}");
        assert_eq!(line.span(), expected.span(), "{source:?}");
        let tokens: Vec<Token<'_>> = line.tokens().collect();
        let fresh_tokens: Vec<Token<'_>> = expected.tokens().collect();
        assert_eq!(tokens, fresh_tokens, "{source:?} line {}", line.index());
        assert_eq!(line.token_count(), fresh_tokens.len());
        assert_eq!(line.facts(), expected.facts());
    }
}

/// The lines before an edit: their texts and spans.
fn snapshot(program: &Program) -> Vec<(String, Range<usize>)> {
    program
        .lines()
        .map(|line| (line.text().to_owned(), line.span()))
        .collect()
}

/// The change keeps the lines outside it (P-5.4), and its old lines are the
/// ones the edit of `bytes` touched, and at most the line before (P-5.5).
#[track_caller]
fn check_change(
    before: &[(String, Range<usize>)],
    bytes: &Range<usize>,
    after: &Program,
    change: &Change,
) {
    let (old, new) = (change.old_lines(), change.new_lines());
    assert_eq!(old.start, new.start, "{change:?}");
    assert!(
        old.end <= before.len() && new.end <= after.line_count(),
        "{change:?}"
    );
    assert_eq!(after.line_count(), before.len() - old.len() + new.len());
    for (index, (text, _)) in before.iter().enumerate().take(old.start) {
        assert_eq!(
            after.line(index).unwrap().text(),
            text,
            "line {index} before {change:?}"
        );
    }
    for (offset, (text, _)) in before.iter().skip(old.end).enumerate() {
        let index = new.end + offset;
        assert_eq!(
            after.line(index).unwrap().text(),
            text,
            "line {index} after {change:?}"
        );
    }

    let last = before.len() - 1;
    let touched = |index: usize| {
        let span = &before[index].1;
        span.start <= bytes.end && (bytes.start < span.end || index == last)
    };
    for index in old.clone() {
        let joins_next = index + 1 < before.len()
            && before[index].0.ends_with('\r')
            && before[index + 1].1.start == bytes.start
            && touched(index + 1);
        assert!(
            touched(index) || (index == old.start && joins_next),
            "line {index} of {change:?} for the edit of {bytes:?}"
        );
    }
}

/// Applies `replace` and checks everything.
#[track_caller]
fn edit(program: &mut Program, bytes: Range<usize>, text: &str) -> Change {
    let mut expected = program.source().to_owned();
    expected.replace_range(bytes.clone(), text);
    let before = snapshot(program);
    let change = program.replace(bytes.clone(), text).unwrap();
    assert_same(program, &expected);
    check_change(&before, &bytes, program, &change);
    change
}

#[test]
fn p5_1_a_byte_edit_replaces_the_bytes() {
    let mut program = Program::new("N10 G0 X1\nN20 G1 Y2\nM30\n", Dialect::fanuc_mill()).unwrap();
    let change = edit(&mut program, 8..9, "15.5");
    assert_eq!(program.source(), "N10 G0 X15.5\nN20 G1 Y2\nM30\n");
    assert_eq!((change.old_lines(), change.new_lines()), (0..1, 0..1));

    let change = edit(&mut program, 13..23, "");
    assert_eq!(program.source(), "N10 G0 X15.5\nM30\n");
    assert_eq!((change.old_lines(), change.new_lines()), (1..2, 1..1));
}

#[test]
fn p5_1_refused_edits_change_nothing() {
    let mut program = Program::new("X1\n(\u{e9})\n", Dialect::default()).unwrap();
    let before = snapshot(&program);
    let len = program.source().len();

    let (start, end) = (3, 2);
    let error = program.replace(start..end, "").unwrap_err();
    assert_eq!(
        error.kind(),
        ProgramErrorKind::OutOfBounds {
            start: 3,
            end: 2,
            limit: len
        }
    );
    assert!(error.to_string().starts_with("out-of-bounds"), "{error}");
    let error = program.replace(0..len + 1, "").unwrap_err();
    assert_eq!(
        error.kind(),
        ProgramErrorKind::OutOfBounds {
            start: 0,
            end: len + 1,
            limit: len
        }
    );
    let error = program.replace(5..6, "").unwrap_err();
    assert_eq!(
        error.kind(),
        ProgramErrorKind::NotCharBoundary { offset: 5 }
    );
    assert!(
        error.to_string().starts_with("not-char-boundary"),
        "{error}"
    );
    let error = program.replace_lines(1..4, "").unwrap_err();
    assert_eq!(
        error.kind(),
        ProgramErrorKind::OutOfBounds {
            start: 1,
            end: 4,
            limit: 2
        }
    );

    assert_eq!(snapshot(&program), before);
    assert_same(&program, "X1\n(\u{e9})\n");
}

#[test]
fn p5_2_a_line_edit_replaces_whole_lines() {
    let mut program = Program::new("A1\nB2\r\nC3", Dialect::default()).unwrap();
    let change = program.replace_lines(1..2, "X1\nY2\n").unwrap();
    assert_same(&program, "A1\nX1\nY2\nC3");
    assert_eq!((change.old_lines(), change.new_lines()), (1..2, 1..3));

    // Insert before line 0, delete line 1, append at the end.
    program.replace_lines(0..0, "%\n").unwrap();
    assert_same(&program, "%\nA1\nX1\nY2\nC3");
    let change = program.replace_lines(1..2, "").unwrap();
    assert_same(&program, "%\nX1\nY2\nC3");
    assert_eq!((change.old_lines(), change.new_lines()), (1..2, 1..1));
    let lines = program.line_count();
    program.replace_lines(lines..lines, "\nM30").unwrap();
    assert_same(&program, "%\nX1\nY2\nC3\nM30");

    // Everything, and then nothing at all.
    let lines = program.line_count();
    program.replace_lines(0..lines, "").unwrap();
    assert_same(&program, "");
    assert_eq!(program.line_count(), 1);
}

#[test]
fn p5_2_text_without_a_terminator_joins_the_next_line() {
    let mut program = Program::new("A\nB\nC", Dialect::default()).unwrap();
    let change = program.replace_lines(1..2, "X").unwrap();
    assert_same(&program, "A\nXC");
    assert_eq!((change.old_lines(), change.new_lines()), (1..3, 1..2));
}

#[test]
fn p5_3_terminators_join_and_split_as_in_the_edited_source() {
    let mut program = Program::new("A\rB\n", Dialect::default()).unwrap();
    // A `\n` after the `\r` of line 0 makes one `\r\n`: line 0 is in the change.
    let change = edit(&mut program, 2..2, "\n");
    assert_eq!(program.source(), "A\r\nB\n");
    assert_eq!((change.old_lines(), change.new_lines()), (0..1, 0..1));

    // Deleting the `\n` of `\r\n` leaves a `\r` terminator.
    edit(&mut program, 2..3, "");
    assert_eq!(program.line(0).unwrap().terminator(), "\r");
    // Deleting the `\r` that ended line 0 joins the lines.
    edit(&mut program, 1..2, "");
    assert_eq!(program.line_count(), 1);
}

/// Every edit of small texts at every pair of boundaries agrees with a fresh
/// build and reports a local change.
#[test]
fn p5_3_every_small_edit_agrees_with_a_fresh_build() {
    let sources = [
        "",
        "\n",
        "\r",
        "\r\n",
        "\n\r",
        "A\rB",
        "X1\r\nY2\nZ3\r",
        "G0\r\r\nM3 (\u{e9})\n\n",
        "/N1 #1=2;c\r\n",
    ];
    let texts = ["", "\n", "\r", "\r\n", "X1", "N5\r", "\nG0", "(\u{e9}\r\n"];
    let mut edits = 0;
    for source in sources {
        let boundaries: Vec<usize> = (0..=source.len())
            .filter(|&i| source.is_char_boundary(i))
            .collect();
        for (i, &start) in boundaries.iter().enumerate() {
            for &end in &boundaries[i..] {
                for text in texts {
                    for dialect in [Dialect::fanuc_mill(), Dialect::siemens_iso()] {
                        let mut program = Program::new(source, dialect).unwrap();
                        edit(&mut program, start..end, text);
                        edits += 1;
                    }
                }
            }
        }
    }
    assert!(edits > 2000, "{edits}");
}

#[test]
fn p5_5_an_edit_in_a_long_program_changes_one_line() {
    let mut source = String::new();
    for n in 0..2000 {
        writeln!(source, "N{n} G1 X{n}.5 Y-{n}").unwrap();
    }
    let mut program = Program::new(source.as_str(), Dialect::fanuc_mill()).unwrap();
    let line = program.line(1000).unwrap().span();
    let change = edit(&mut program, line.start + 7..line.start + 8, "0");
    assert_eq!(
        program.line(1000).unwrap().content(),
        "N1000 G0 X1000.5 Y-1000"
    );
    assert_eq!(
        (change.old_lines(), change.new_lines()),
        (1000..1001, 1000..1001)
    );
    let change = program.replace_lines(1500..1500, "M0\nM1\n").unwrap();
    assert_eq!(
        (change.old_lines(), change.new_lines()),
        (1500..1500, 1500..1502)
    );
    assert_eq!(
        program.line(1502).unwrap().content(),
        "N1500 G1 X1500.5 Y-1500"
    );
    assert_eq!(program.line_count(), 2002);
}

#[test]
fn p5_4_changes_compare_and_print_as_their_lines() {
    let mut program = Program::new("G0 X1\nM30\n", Dialect::fanuc_mill()).unwrap();
    let mut other = Program::new("G0 X1\nM30\n", Dialect::fanuc_mill()).unwrap();
    let change = program.replace_lines(1..1, "G1 X2\nG1 X3\n").unwrap();
    let same_lines = other.replace_lines(1..1, "G1 X9\nG1 X8\n").unwrap();
    assert_eq!(format!("{change:?}"), "Change { old: 1..1, new: 1..3 }");
    assert_eq!(change, same_lines);
    let hash = |change: &Change| {
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
        BuildHasherDefault::<DefaultHasher>::default().hash_one(change)
    };
    assert_eq!(hash(&change), hash(&same_lines));
}
