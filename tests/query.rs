//! Queries (query specification).

use std::ops::Range;

use nclex::dialect::Dialect;
use nclex::number::Decimal;
use nclex::program::Program;
use nclex::query::{Query, QueryErrorKind, block, motion_mode_lines, program_index, tool_changes};

fn program(source: &str) -> Program {
    Program::new(source, Dialect::fanuc_mill()).unwrap()
}

fn number(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// Line, span and text of every match.
fn found(query: &Query, program: &Program) -> Vec<(usize, Range<usize>, String)> {
    query
        .find(program.lines())
        .map(|m| (m.line().index(), m.span(), m.text().to_owned()))
        .collect()
}

#[test]
fn s1_lines_in_a_range() {
    let program = program("A\nB\nC\n");
    let indices = |range: Range<usize>| -> Vec<usize> {
        program.lines_in(range).map(|l| l.index()).collect()
    };
    assert_eq!(indices(1..3), [1, 2]);
    assert_eq!(indices(1..100), [1, 2]);
    assert_eq!(indices(5..9), [] as [usize; 0]);
    let (start, end) = (2, 1);
    assert_eq!(indices(start..end), [] as [usize; 0]);
    assert_eq!(
        program
            .lines_in(0..2)
            .rev()
            .map(|l| l.index())
            .collect::<Vec<_>>(),
        [1, 0]
    );
}

#[test]
fn s2_1_text_is_found_left_to_right_without_overlap() {
    let program = program("N10 G0 X1 (X1 here)\nN20 x10 X1X1\n   \naaa\n");
    assert_eq!(
        found(&Query::text("x1"), &program),
        [
            (0, 7..9, "X1".to_owned()),
            (1, 4..6, "x1".to_owned()),
            (1, 8..10, "X1".to_owned()),
            (1, 10..12, "X1".to_owned()),
        ]
    );
    assert_eq!(
        found(&Query::text("aa"), &program),
        [(3, 0..2, "aa".to_owned())]
    );
    assert_eq!(found(&Query::text(""), &program).len(), 0);
    // The blank line is not searched; the spaces of other lines are.
    let spaces: Vec<_> = found(&Query::text("  "), &program)
        .into_iter()
        .map(|(line, ..)| line)
        .collect();
    assert_eq!(spaces, [] as [usize; 0]);
    let first = Query::text("x1").find(program.lines()).next().unwrap();
    assert_eq!(first.block_number(), Some(10));
}

#[test]
fn s2_2_case_sensitive_text() {
    let program = program("N20 x10 X1X1\n(\u{c9}t\u{e9})\n");
    assert_eq!(
        found(&Query::text("x1").case_sensitive(true), &program),
        [(0, 4..6, "x1".to_owned())]
    );
    // Non-ASCII letters compare exactly.
    let query = Query::text("\u{e9}").in_comments(true);
    assert_eq!(found(&query, &program), [(1, 4..6, "\u{e9}".to_owned())]);
}

#[test]
fn s2_3_comments_are_skipped_unless_asked() {
    let program = program("X1 (X1) ;X1\n");
    assert_eq!(
        found(&Query::text("X1"), &program),
        [(0, 0..2, "X1".to_owned())]
    );
    assert_eq!(
        found(&Query::text("X1").in_comments(true), &program).len(),
        3
    );
    // Overlapping a comment is not lying inside it.
    assert_eq!(
        found(&Query::text("1 ("), &program),
        [(0, 1..4, "1 (".to_owned())]
    );
}

#[test]
fn s2_4_words_with_conditions() {
    let program = program("G1 F300 X1\nF300.0 F1200 F#1 f50\nF[#2*2]\n");
    let lines = |query: &Query| -> Vec<(usize, String)> {
        query
            .find(program.lines())
            .map(|m| (m.line().index(), m.text().to_owned()))
            .collect()
    };
    assert_eq!(lines(&Query::word('f')).len(), 6);
    assert_eq!(
        lines(&Query::word('F').value(number("300"))),
        [(0, "F300".to_owned()), (1, "F300.0".to_owned())]
    );
    assert_eq!(
        lines(&Query::word('F').value(number("50")).value(number("1200"))),
        [(1, "F1200".to_owned()), (1, "f50".to_owned())]
    );
    assert_eq!(
        lines(&Query::word('F').min(number("300")).max(number("1200"))),
        [
            (0, "F300".to_owned()),
            (1, "F300.0".to_owned()),
            (1, "F1200".to_owned())
        ]
    );
    assert_eq!(
        lines(&Query::word('F').min(number("1201"))),
        [] as [(usize, String); 0]
    );
    let span = Query::word('X')
        .find(program.lines())
        .next()
        .unwrap()
        .span();
    assert_eq!(span, 8..10);
}

#[test]
fn s2_5_codes() {
    let program = program("G1 G01 G1.0 G10 M1\ng00 G0\nM08\nG54.1 G54\n");
    let lines = |code: &str| -> Vec<(usize, String)> {
        Query::code(code)
            .unwrap()
            .find(program.lines())
            .map(|m| (m.line().index(), m.text().to_owned()))
            .collect()
    };
    assert_eq!(
        lines("G01"),
        [
            (0, "G1".to_owned()),
            (0, "G01".to_owned()),
            (0, "G1.0".to_owned())
        ]
    );
    assert_eq!(lines("g0"), [(1, "g00".to_owned()), (1, "G0".to_owned())]);
    assert_eq!(lines("M8"), [(2, "M08".to_owned())]);
    assert_eq!(lines("G54.1"), [(3, "G54.1".to_owned())]);
    for bad in [
        "",
        "G",
        "X1",
        "G1A",
        "G-1",
        "G1.",
        "M 8",
        "G1234567890123456789",
    ] {
        let error = Query::code(bad).unwrap_err();
        assert_eq!(error.kind(), QueryErrorKind::BadCode, "{bad:?}");
        assert!(error.to_string().starts_with("bad-code"), "{error}");
    }
}

#[test]
fn s3_1_tool_changes() {
    let program = program("T1 M6\nT1\nT2\nT#1\nT#1\nT2\n(T9)\nN5 T2 T3\nT2.0\nT2.5\n");
    let changes: Vec<_> = tool_changes(program.lines(), 'T')
        .map(|c| (c.line().index(), c.tool()))
        .collect();
    assert_eq!(
        changes,
        [
            (0, Some(1)),
            (2, Some(2)),
            (3, None),
            (4, None),
            (5, Some(2)),
            (9, None)
        ]
    );
    let from_three: Vec<_> = tool_changes(program.lines_in(3..9), 'T')
        .map(|c| c.line().index())
        .collect();
    assert_eq!(from_three, [3, 4, 5]);
}

#[test]
fn s3_2_motion_mode_lines() {
    let program = program("G0 X1\nG01\nG2.0\nG04 P1\nG3.5\nM3\nG17 g1\nX5\n");
    let lines: Vec<_> = motion_mode_lines(program.lines())
        .map(|l| l.index())
        .collect();
    assert_eq!(lines, [0, 1, 2, 6]);
}

#[test]
fn s3_2_motion_codes_come_from_the_dialect() {
    use nclex::dialect::Code;
    use nclex::modal::{Effect, Motion};

    let arc = Code::new()
        .with_effect(Effect::Motion(Motion::ArcClockwise))
        .unwrap();
    let shop = Dialect::new("shop")
        .unwrap()
        .with_code('G', number("2"), Code::new())
        .and_then(|d| d.with_code('G', number("102"), arc))
        .unwrap();
    let program = Program::new("G2 X1\nG102 X1\nG1 X2\nG81 Z-1\n", shop).unwrap();
    let lines: Vec<_> = motion_mode_lines(program.lines())
        .map(|l| l.index())
        .collect();
    assert_eq!(lines, [1, 2]);
}

#[test]
fn s3_3_blocks_by_number() {
    let program = program("N10 G0\nN20\nN20 X1\n/N30\n(N40)\n");
    assert_eq!(block(program.lines(), 20).map(|l| l.index()), Some(1));
    assert_eq!(block(program.lines(), 30).map(|l| l.index()), Some(3));
    assert_eq!(block(program.lines(), 40).map(|l| l.index()), None);
    assert_eq!(
        block(program.lines_in(2..5), 20).map(|l| l.index()),
        Some(2)
    );
}

/// Line and number of every program start.
fn starts(index: &nclex::query::ProgramIndex<'_>) -> Vec<(usize, i64)> {
    index
        .starts()
        .iter()
        .map(|start| (start.line().index(), start.number()))
        .collect()
}

#[test]
fn s3_4_lines_that_start_a_program() {
    let program = program(
        "%\nO1000 (MAIN)\nG0 X1\nM98 P2000\nM30\nN5 O2000\nG1 X2 F100 O3000\n%O0010\nO1.5\nO#1\n(O4000)\no20\nO-7\nO2000\nM99\n%\n:5000\n",
    );
    let index = program_index(program.lines());
    assert_eq!(
        starts(&index),
        [
            (1, 1000),
            (5, 2000),
            (6, 3000),
            (7, 10),
            (11, 20),
            (12, -7),
            (13, 2000)
        ]
    );
}

#[test]
fn s3_4_the_target_of_a_call() {
    let program = program("O1000\nM98 P2000\nM30\nO2000\nG1 X1\nM99\nO0500\nM99\nO2000\nM99\n");
    let index = program_index(program.lines());
    // The caller reads the call; the index finds its target.
    let call = Query::word('P').find(program.lines()).next().unwrap();
    let target = call.text()[1..].parse::<i64>().unwrap();
    assert_eq!(
        index.get(target).map(|line| line.index()),
        Some(3),
        "the first O2000"
    );
    assert_eq!(index.get(500).map(|line| line.content()), Some("O0500"));
    assert_eq!(index.get(1000).map(|line| line.index()), Some(0));
    assert!(index.get(3000).is_none());
    assert!(index.get(i64::MIN).is_none() && index.get(i64::MAX).is_none());
}

#[test]
fn s3_4_programs_in_a_range_of_lines() {
    let program = program("O1\nO2\nO3\nO4\n");
    let index = program_index(program.lines_in(1..3));
    assert_eq!(starts(&index), [(1, 2), (2, 3)]);
    assert!(index.get(1).is_none());
    let none = program_index(program.lines_in(9..20));
    assert!(none.starts().is_empty() && none.get(1).is_none());
}

#[test]
fn s3_4_a_program_without_starts() {
    let program = program("G0 X1\n(ONE)\nM30\n");
    let index = program_index(program.lines());
    assert!(index.starts().is_empty());
    assert!(index.get(0).is_none());
}
