//! Path geometry (state specification, section 4): the length of every motion
//! line, and the path lengths of a program.
#![cfg(feature = "state")]

use nclex::dialect::{Code, Dialect};
use nclex::modal::{Effect, Units};
use nclex::number::Decimal;
use nclex::path::{Measure, Reason, path_lengths, segments};
use nclex::program::Program;

fn program(text: &str) -> Program {
    Program::new(text, Dialect::fanuc_mill()).unwrap()
}

fn decimal(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// The measure of every motion line, as `(line, measure)`.
fn measures(program: &Program, digits: u8) -> Vec<(usize, Measure)> {
    segments(program, digits)
        .map(|(line, measure)| (line.index(), measure))
        .collect()
}

/// The measure of the last motion line of `text` (Fanuc mill, 3 decimals).
fn last(text: &str) -> Measure {
    last_in(&program(text), 3)
}

fn last_in(program: &Program, digits: u8) -> Measure {
    measures(program, digits).pop().unwrap().1
}

fn linear(text: &str) -> Measure {
    Measure::Linear(decimal(text))
}

fn arc(text: &str) -> Measure {
    Measure::Arc(decimal(text))
}

#[test]
fn m_4_1_only_motion_lines_are_measured() {
    let program = program("G0 X0 Y0 Z0\n(c)\nG90\n\nX3 Y4\nT1 M6\nG1 Z-12\n");
    assert_eq!(
        measures(&program, 3),
        [
            (0, Measure::Unmeasured(Reason::Position)),
            (4, Measure::Rapid(decimal("5"))),
            (6, linear("12")),
        ]
    );
}

#[test]
fn m_4_1_lines_whose_axis_words_are_not_a_move() {
    // `G4` `no-move`, `G65` `call`, `G92` `set-position` (M-2.6, M-2.7).
    let dialect = [
        ("4", Effect::NoMove),
        ("65", Effect::Call),
        ("92", Effect::SetPosition),
    ]
    .into_iter()
    .fold(Dialect::fanuc_mill(), |dialect, (code, effect)| {
        let entry = Code::new().with_effect(effect).unwrap();
        dialect.with_code('G', decimal(code), entry).unwrap()
    });
    let text = "G0 X0 Y0 Z0\nG1 X1 F100\nG4 X2.\nX3\nG92 X0\nG1 X10\nG65 P1 X5\nG1 X20\n";
    let program = Program::new(text, dialect).unwrap();
    assert_eq!(
        measures(&program, 3),
        [
            (0, Measure::Unmeasured(Reason::Position)),
            (1, linear("1")),
            (3, linear("2")),
            (5, linear("10")),
            (7, Measure::Unmeasured(Reason::Position)),
        ]
    );
}

#[test]
fn m_4_1_lengths_are_rounded_ties_away_from_zero() {
    let p = program("G0 X0 Y0\nG1 X0.0005\nX0\nX2.5\nX0.004");
    let lengths: Vec<_> = measures(&p, 3).into_iter().map(|(_, m)| m).collect();
    assert_eq!(
        lengths,
        [
            Measure::Unmeasured(Reason::Position),
            linear("0.001"),
            linear("0.001"),
            linear("2.5"),
            linear("2.496"),
        ]
    );
    let Measure::Linear(length) = last_in(&p, 0) else {
        panic!("a linear move")
    };
    assert_eq!(
        (length, length.scale()),
        (decimal("2"), 0),
        "2.496 to 0 places"
    );
    let Measure::Linear(length) = last_in(&program("G0 X0\nG1 X2.5"), 0) else {
        panic!("a linear move")
    };
    assert_eq!(length, decimal("3"), "2.5 is a tie");
}

#[test]
fn m_4_1_lengths_have_the_requested_scale() {
    let Measure::Linear(length) = last_in(&program("G0 X0 Y0\nG1 X3 Y4\n"), 4) else {
        panic!("a linear move")
    };
    assert_eq!(length.scale(), 4);
    assert_eq!(length.to_string(), "5.0000");
    let Measure::Linear(length) = last_in(&program("G0 X0\nG1 X0.5\n"), 30) else {
        panic!("a linear move")
    };
    assert_eq!(length.scale(), 18, "more than 18 decimals counts as 18");
}

#[test]
fn m_4_2_canned_cycles_are_not_measured() {
    assert_eq!(
        last("G0 X0 Y0 Z5\nG81 X1 Y1 Z-2 R1"),
        Measure::Unmeasured(Reason::Cycle)
    );
    assert_eq!(
        last("G0 X0 Y0 Z5\nG81 X1 R1\nG80 G0 X2"),
        Measure::Rapid(decimal("1"))
    );
}

#[test]
fn m_4_2_an_axis_known_at_one_end_only() {
    assert_eq!(
        last("G0 X0\nG1 X3 Y4"),
        Measure::Unmeasured(Reason::Position)
    );
    assert_eq!(
        last("G0 X0 Y0\nG28 X0\nG1 X1"),
        Measure::Unmeasured(Reason::Position)
    );
    assert_eq!(
        last("G0 X0 Y0\nG1 X#1"),
        Measure::Unmeasured(Reason::Position)
    );
    assert_eq!(last("G0 X0 Y0\nG1 X3 Y4"), linear("5"), "Z never moved");
}

#[test]
fn m_4_2_only_x_y_z_count() {
    // An axis that does not move: unknown at both ends, or equal ends.
    assert_eq!(last("G0 X0 Y0 Z0\nG1 X1"), linear("1"));
    assert_eq!(last("G0 X0 Y0 Z0 A90\nG1 X1 A90"), linear("1"));
    assert_eq!(last("G0 X0 Y0 Z0 A90\nG1 X1 A90.000"), linear("1"));
    let lathe = Dialect::fanuc_mill().with_axes("XZ".chars()).unwrap();
    let p = Program::new("G0 X0 Z0\nG1 X3 Z4 Y7", lathe).unwrap();
    assert_eq!(last_in(&p, 3), linear("5"), "Y is not an axis here");
}

#[test]
fn m_4_2_a_line_that_moves_another_axis_is_not_measured() {
    let axis = Measure::Unmeasured(Reason::Axis);
    assert_eq!(last("G0 X0 Y0 Z0 A0\nG1 A90"), axis, "a turn alone");
    assert_eq!(
        last("G0 X0 Y0 Z0 A0\nG1 X1 A90"),
        axis,
        "a turn with a move"
    );
    assert_eq!(last("G0 X0 Y0 Z0\nG1 X1 A90"), axis, "A known at one end");
    assert_eq!(
        last("G0 X0 Y0 Z0 A0\nG1 X1 A#1"),
        axis,
        "A unknown at the end"
    );
    let p = Program::new("G0 X0 Y0 Z0 W0\nG1 W5", Dialect::generic_iso()).unwrap();
    assert_eq!(last_in(&p, 3), axis, "a linear axis beside Z");
    assert_eq!(last("G0 X0 Y0 Z0 A0\nG1 X#2 A90"), axis, "before position");
    assert_eq!(last("G0 X0 Y0 Z0 A0\nG2 X10 Y0 A90"), axis, "before centre");
    assert_eq!(
        last("G0 X0 Y0 Z0 A0\nG81 X1 Z-5 R1 A90"),
        Measure::Unmeasured(Reason::Cycle),
        "a cycle first"
    );
    // A lathe's incremental address moves X, which is measured.
    let p = Program::new("G0 X0 Z0\nG1 U-2. W-1.", Dialect::fanuc_turn()).unwrap();
    assert_eq!(last_in(&p, 3), linear("2.236"));
    let p = Program::new("G0 X0 Z0 C0\nG1 H90.", Dialect::fanuc_turn()).unwrap();
    assert_eq!(last_in(&p, 3), axis, "H moves C");
}

#[test]
fn m_4_3_straight_moves() {
    assert_eq!(last("G0 X0 Y0 Z0\nG1 X3 Y4 Z12"), linear("13"));
    assert_eq!(
        last("G0 X1 Y1 Z1\nG91 G0 X1 Y1 Z1"),
        Measure::Rapid(decimal("1.732"))
    );
    assert_eq!(last("G0 X0 Y0\nG1 X1\nX1"), linear("0"));
}

#[test]
fn m_4_4_arcs_in_each_plane() {
    assert_eq!(last("G0 X0 Y0 Z0\nG17 G2 X10 Y10 I10"), arc("15.708"));
    assert_eq!(last("G0 X0 Y0 Z0\nG18 G2 Z10 X10 K10"), arc("15.708"));
    assert_eq!(last("G0 X0 Y0 Z0\nG19 G2 Y10 Z10 J10"), arc("15.708"));
    assert_eq!(
        last("G0 X0 Y0 Z0\nG18 G2 Z10 X10 I10"),
        arc("47.124"),
        "in ZX, I is the second centre word: the centre is (Z0, X10)"
    );
}

#[test]
fn m_4_4_plane_axes_must_be_known() {
    let lathe = Dialect::fanuc_mill().with_axes("XZ".chars()).unwrap();
    let p = Program::new("G0 X0 Z0\nG2 X10 Y10 I10", lathe).unwrap();
    assert_eq!(last_in(&p, 3), Measure::Unmeasured(Reason::Position));
}

#[test]
fn m_4_5_centre_from_r() {
    assert_eq!(last("G0 X0 Y0 Z0\nG2 X10 Y10 R10"), arc("15.708"));
    assert_eq!(last("G0 X0 Y0 Z0\nG3 X10 Y10 R10"), arc("15.708"));
    assert_eq!(last("G0 X0 Y0 Z0\nG2 X10 Y10 R-10"), arc("47.124"));
    assert_eq!(last("G0 X0 Y0 Z0\nG3 X10 Y10 R-10"), arc("47.124"));
    assert_eq!(
        last("G0 X0 Y0 Z0\nG2 X10 Y10 R10 I5 J-5"),
        arc("15.708"),
        "R wins"
    );
    assert_eq!(
        last("G0 X0 Y0 Z0\nG2 X20 R10"),
        arc("31.416"),
        "a half circle"
    );
}

#[test]
fn m_4_5_no_centre_from_r() {
    let none = Measure::Unmeasured(Reason::Centre);
    assert_eq!(
        last("G0 X0 Y0 Z0\nG2 X10 Y10 R5"),
        none,
        "chord longer than 2R"
    );
    assert_eq!(last("G0 X0 Y0 Z0\nG2 X0 Y0 R5"), none, "no chord");
    assert_eq!(last("G0 X0 Y0 Z0\nG2 X10 R0"), none);
}

/// The measure of the last motion line of `text`, in millimetres, with an
/// arc tolerance.
fn last_with_tolerance(text: &str, tolerance: &str) -> Measure {
    let dialect = Dialect::fanuc_mill()
        .with_arc_tolerance(Units::Millimetre, decimal(tolerance))
        .unwrap();
    last_in(&Program::new(text, dialect).unwrap(), 3)
}

#[test]
fn m_4_5_a_chord_within_the_arc_tolerance_is_a_half_circle() {
    // Half chords of 3.501 and 3.502: |R| exceeded by 0.001 and by exactly
    // the built-in tolerance of 0.002.
    assert_eq!(last("G0 X0 Y0 Z0\nG2 X7.002 R3.5"), arc("10.999"));
    assert_eq!(last("G0 X0 Y0 Z0\nG3 X7.002 R-3.5"), arc("10.999"));
    assert_eq!(last("G0 X0 Y0 Z0\nG2 X7.004 R3.5"), arc("11.002"));
    // End points rounded by CAM: the chord exceeds 2R by 4.6 µm.
    assert_eq!(
        last("G0 X-24.5 Y-50 Z0\nG3 X-17.5 Y-49.992 R-3.5"),
        arc("10.996")
    );
    // In the ZX plane, with a helical move along Y.
    assert_eq!(last("G18 G0 X0 Y0 Z0\nG2 Z7.002 Y1 R3.5"), arc("11.044"));
}

#[test]
fn m_4_5_a_chord_beyond_the_arc_tolerance_has_no_centre() {
    let none = Measure::Unmeasured(Reason::Centre);
    assert_eq!(last("G0 X0 Y0 Z0\nG2 X7.004000001 R3.5"), none);
    assert_eq!(last("G0 X0 Y0 Z0\nG2 X7.0042 R3.5"), none);
    assert_eq!(
        last_with_tolerance("G0 X0 Y0 Z0\nG2 X7.0042 R3.5", "0.0021"),
        arc("11.002")
    );
    // A tolerance of 0 is nctab's behaviour.
    assert_eq!(
        last_with_tolerance("G0 X0 Y0 Z0\nG2 X7.002 R3.5", "0"),
        none
    );
    assert_eq!(
        last_with_tolerance("G0 X-24.5 Y-50 Z0\nG3 X-17.5 Y-49.992 R-3.5", "0"),
        none
    );
}

#[test]
fn m_4_5_the_arc_tolerance_of_the_lines_units() {
    let none = Measure::Unmeasured(Reason::Centre);
    // 0.0002 in inches: |R| exceeded by exactly that is a half circle.
    assert_eq!(last("G20 G0 X0 Y0 Z0\nG2 X7.0004 R3.5"), arc("10.996"));
    // An excess of 0.001, within 0.002 in millimetres, is not in inches.
    assert_eq!(last("G20 G0 X0 Y0 Z0\nG2 X7.002 R3.5"), none);
    assert_eq!(last("G21 G0 X0 Y0 Z0\nG2 X7.002 R3.5"), arc("10.999"));
    // The units a code sets on the arc's own line.
    assert_eq!(last("G0 X0 Y0 Z0\nG20 G2 X7.002 R3.5"), none);
}

#[test]
fn m_4_5_an_r_expression_is_ignored() {
    assert_eq!(last("G0 X0 Y0 Z0\nG2 X10 Y10 R#1 I10"), arc("15.708"));
    assert_eq!(
        last("G0 X0 Y0 Z0\nG2 X10 Y10 R[#1]"),
        Measure::Unmeasured(Reason::Centre)
    );
    assert_eq!(
        last("G0 X0 Y0 Z0\nG2 X10 Y10 R1234567890123456789"),
        Measure::Unmeasured(Reason::Range)
    );
}

#[test]
fn m_4_6_centre_from_i_j_k() {
    assert_eq!(
        last("G0 X10 Y0 Z0\nG2 X10 Y0 I-10"),
        arc("62.832"),
        "full circle"
    );
    assert_eq!(last("G0 X10 Y0 Z0\nG3 X0 Y10 I-10"), arc("15.708"));
    assert_eq!(last("G0 X10 Y0 Z0\nG2 X0 Y10 I-10"), arc("47.124"));
    assert_eq!(
        last("G0 X0 Y10 Z0\nG3 X-10 Y0 J-10"),
        arc("15.708"),
        "I is 0"
    );
    let none = Measure::Unmeasured(Reason::Centre);
    assert_eq!(last("G0 X10 Y0 Z0\nG2 X0 Y10"), none, "no centre words");
    assert_eq!(last("G0 X10 Y0 Z0\nG2 X0 Y10 K1"), none, "K is not in XY");
    assert_eq!(last("G0 X10 Y0 Z0\nG2 X0 Y10 I-10 J#1"), none);
    assert_eq!(
        last("G0 X10 Y0 Z0\nG2 X0 Y10 I-1234567890123456789"),
        Measure::Unmeasured(Reason::Range)
    );
}

#[test]
fn m_4_6_absolute_centres() {
    let dialect = Dialect::fanuc_mill().with_absolute_arc_centres(true);
    let p = Program::new("G0 X10 Y0 Z0\nG3 X0 Y10 I0 J0", dialect).unwrap();
    assert_eq!(last_in(&p, 3), arc("15.708"));
}

#[test]
fn m_4_7_helical_arcs() {
    assert_eq!(last("G0 X10 Y0 Z0\nG3 X10 Y0 Z5 I-10"), arc("63.031"));
    assert_eq!(last("G0 X10 Y0 Z0 A5\nG3 X10 Y0 I-10 A5"), arc("62.832"));
    assert_eq!(
        last("G0 X10 Y0 Z0 A0\nG3 X10 Y0 I-10 A5"),
        Measure::Unmeasured(Reason::Axis)
    );
}

#[test]
fn m_4_7_the_radius_is_from_the_start() {
    // The end is not on the circle: the length uses the start radius.
    assert_eq!(last("G0 X10 Y0 Z0\nG3 X0 Y20 I-10"), arc("15.708"));
}

#[test]
fn m_4_9_path_lengths() {
    let p = program(
        "G0 X0 Y0 Z0\nG0 X3 Y4\nG1 Z-12\nG2 X13 Y14 I10\nG81 Z-1 R1\nG80\nG28 Z0\nG1 X0 Z1\n",
    );
    let path = path_lengths(&p, 3);
    assert_eq!(path.rapid(), decimal("5"));
    assert_eq!(path.linear(), decimal("12"));
    assert_eq!(path.arc(), decimal("15.708"));
    assert_eq!(path.cutting(), decimal("27.708"));
    assert_eq!(path.total(), decimal("32.708"));
    assert_eq!(path.measured(), 3);
    assert_eq!(
        path.unmeasured(),
        3,
        "line 0, the cycle and the move after G28"
    );
    assert_eq!(path.total().scale(), 3);
}

#[test]
fn m_4_9_a_total_that_does_not_fit() {
    let p = program("G0 X0 Y0 Z0\nG1 X600000000000000000\nX0\nY1\n");
    assert_eq!(
        measures(&p, 0).get(2).map(|(_, m)| *m),
        Some(linear("600000000000000000"))
    );
    let path = path_lengths(&p, 0);
    assert_eq!(path.linear(), decimal("600000000000000001"));
    assert_eq!((path.measured(), path.unmeasured()), (2, 2));
}

#[test]
fn m_4_8_a_length_that_does_not_fit() {
    let p = program("G0 X-600000000000000000 Y0 Z0\nG1 X600000000000000000\n");
    assert_eq!(last_in(&p, 0), Measure::Unmeasured(Reason::Range));
    let p = program("G0 X0 Y0 Z0\nG1 X100\n");
    assert_eq!(
        last_in(&p, 17),
        Measure::Unmeasured(Reason::Range),
        "100 × 10^17"
    );
}

#[test]
fn measure_gives_the_length() {
    assert_eq!(linear("2").length(), Some(decimal("2")));
    assert_eq!(Measure::Unmeasured(Reason::Cycle).length(), None);
}

#[test]
fn m_4_3_straight_moves_are_exact_at_any_scale() {
    // The squares need more than 128 bits: 10^17 at 18 decimals.
    let p = program("G0 X0.000000000000000001 Y0 Z0\nG1 X100000000000000000\n");
    assert_eq!(last_in(&p, 0), linear("100000000000000000"));
    assert_eq!(last_in(&p, 3), Measure::Unmeasured(Reason::Range));
    // Each square fits 128 bits, their sum does not.
    let start = "G0 X0.000000000000000001 Y0.000000000000000001 Z0.000000000000000001\n";
    let p = program(&format!("{start}G1 X15 Y15\nZ15\n"));
    let lengths: Vec<_> = measures(&p, 3).into_iter().map(|(_, m)| m).collect();
    assert_eq!(lengths[1..], [linear("21.213"), linear("15")]);
    let p = program(&format!("{start}G1 X15 Y15 Z15\n"));
    assert_eq!(last_in(&p, 3), linear("25.981"));
    let p = program("G0 X0.000000000000000002 Y0 Z0\nG1 X0.500000000000000001\n");
    assert_eq!(last_in(&p, 0), linear("0"), "just below the tie");
    let p = program("G0 X0.000000000000000001 Y0 Z0\nG1 X0.500000000000000001\n");
    assert_eq!(last_in(&p, 0), linear("1"), "the tie");
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(2000))]

    /// The rounded length `m` (3 decimals) of a move by `(x, y, z)` (4 decimals)
    /// satisfies `m − ½ ≤ √S·10³ < m + ½`: `(2m − 1)²·100 ≤ 4S < (2m + 1)²·100`
    /// with `S` the exact sum of squares at 8 decimals.
    #[test]
    fn m_4_3_straight_lengths_round_half_away_from_zero(
        x in -10_000_000_000_i64..10_000_000_000,
        y in -10_000_000_000_i64..10_000_000_000,
        z in -10_000_i64..10_000,
    ) {
        let text = format!(
            "G0 X0 Y0 Z0\nG1 X{} Y{} Z{}\n",
            Decimal::new(x, 4).unwrap(),
            Decimal::new(y, 4).unwrap(),
            Decimal::new(z, 4).unwrap(),
        );
        let Measure::Linear(length) = last(&text) else {
            panic!("a linear move")
        };
        proptest::prop_assert_eq!(length.scale(), 3);
        let m = u128::try_from(length.mantissa()).unwrap();
        let s: u128 = [x, y, z].iter().map(|v| u128::from(v.unsigned_abs()).pow(2)).sum();
        let below = (2 * m).saturating_sub(1).pow(2) * 100;
        let above = (2 * m + 1).pow(2) * 100;
        proptest::prop_assert!(below <= 4 * s && 4 * s < above, "{} for {}", length, text);
    }
}
