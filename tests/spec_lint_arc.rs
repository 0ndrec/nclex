//! Lint specification, section 5: the arc rules (N-5.1), with the differences
//! from nctab N-6.2 to N-6.4.
#![cfg(feature = "lint")]

use nclex::dialect::Dialect;
use nclex::lint::{ArcProblems, Lint, Rule, Severity};
use nclex::modal::Units;
use nclex::number::Decimal;
use nclex::program::Program;

/// `(line, code, message)` of every diagnostic, by value.
type Found = Vec<(Option<usize>, String, String)>;

fn run_in(dialect: Dialect, source: &str) -> Found {
    let program = Program::new(source, dialect).unwrap();
    let summary = Lint::empty()
        .with_rule(ArcProblems::default())
        .run(&program);
    assert!(
        summary
            .diagnostics()
            .iter()
            .all(|d| d.severity() == Severity::Error),
        "every arc diagnostic is an error"
    );
    summary
        .diagnostics()
        .iter()
        .map(|d| (d.line(), d.code().to_owned(), d.message().to_owned()))
        .collect()
}

fn run(source: &str) -> Found {
    run_in(Dialect::fanuc_mill(), source)
}

/// `fanuc-mill` with an arc tolerance of 0 in both unit systems: M-4.5 as
/// nctab has it (N-6.3).
fn strict() -> Dialect {
    Dialect::fanuc_mill()
        .with_arc_tolerance(Units::Millimetre, decimal("0"))
        .and_then(|d| d.with_arc_tolerance(Units::Inch, decimal("0")))
        .unwrap()
}

fn decimal(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn one(line: usize, code: &str, message: &str) -> Found {
    vec![(Some(line), code.to_owned(), message.to_owned())]
}

/// `arc-radius-mismatch` with the built-in tolerance in millimetres.
fn mismatch(line: usize, difference: &str) -> Found {
    mismatch_beyond(line, difference, "0.003")
}

fn mismatch_beyond(line: usize, difference: &str, tolerance: &str) -> Found {
    one(
        line,
        "arc-radius-mismatch",
        &format!("start and end radii differ by {difference}, more than the tolerance {tolerance}"),
    )
}

fn too_small(line: usize, word: &str) -> Found {
    one(
        line,
        "arc-r-too-small",
        &format!("chord is longer than 2*{word}"),
    )
}

const NONE: Found = Vec::new();

const BOTH: &str = "arc gives both R and I/J/K";
const NEITHER: &str = "arc has neither R nor I/J/K";
const FULL: &str = "R cannot describe a full circle; use I/J/K";

// ----------------------------------------------------------- steps 1 and 2

#[test]
fn n5_1_step_1_radius_and_a_centre_word() {
    assert_eq!(
        run("G0 X0 Y0\nG2 X10 Y0 R5 I5\n"),
        one(1, "arc-r-and-ijk", BOTH)
    );
    assert_eq!(
        run("G0 X0 Y0\nG2 X10 Y0 I5 R5\n"),
        one(1, "arc-r-and-ijk", BOTH)
    );
    // Whatever the values, and before the start is known.
    assert_eq!(run("G2 X10 R5 J#1\n"), one(0, "arc-r-and-ijk", BOTH));
}

#[test]
fn n5_1_step_1_only_the_planes_centre_words() {
    // `K` is not a centre word of G17: the `R` arc is a half circle.
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 R5 K5\n"), NONE);
}

#[test]
fn n5_1_step_2_neither() {
    assert_eq!(
        run("G0 X0 Y0\nG2 X10 Y0\n"),
        one(1, "arc-no-center", NEITHER)
    );
    assert_eq!(
        run("G0 X0 Y0\nG3 X10 Y0 K5\n"),
        one(1, "arc-no-center", NEITHER)
    );
    assert_eq!(run("G2\n"), one(0, "arc-no-center", NEITHER));
}

// ------------------------------------------------------------------ step 3

#[test]
fn n5_1_step_3_an_unknown_start_or_end() {
    assert_eq!(run("G2 X10 Y0 R5\n"), NONE);
    assert_eq!(run("G2 X10 Y0 I5\n"), NONE);
    assert_eq!(run("G0 X0\nG2 X10 Y0 I5\n"), NONE);
}

// ------------------------------------------------------- steps 4, 5 and 6

#[test]
fn n5_1_step_5_a_full_circle() {
    assert_eq!(
        run("G0 X1 Y1\nG2 X1 Y1 R5\n"),
        one(1, "arc-r-full-circle", FULL)
    );
    // Equal by value.
    assert_eq!(
        run("G0 X1 Y1\nG3 X1.0 Y1.00 R5\n"),
        one(1, "arc-r-full-circle", FULL)
    );
    // Only `u` and `v` count.
    assert_eq!(
        run("G0 X1 Y1 Z0\nG2 Z5 R5\n"),
        one(1, "arc-r-full-circle", FULL)
    );
}

#[test]
fn n5_1_step_6_radius_too_small() {
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 R4.99\n"), too_small(1, "R4.99"));
    // The word's text, as written.
    assert_eq!(
        run("G0 X0 Y0\ng2 x10 y0 r004.99\n"),
        too_small(1, "r004.99")
    );
    assert_eq!(run("G0 X0 Y0\nG3 X10 Y0 R-4\n"), too_small(1, "R-4"));
    // Half circles either way.
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 R5\nG3 X0 Y0 R-5\n"), NONE);
}

#[test]
fn n5_1_step_6_follows_m_4_5() {
    // Within the reference's 1e-9 of h², without any arc tolerance.
    assert_eq!(
        run_in(strict(), "G0 X0 Y0\nG2 X10.00000000002 Y0 R5\n"),
        NONE
    );
    assert_eq!(
        run_in(strict(), "G0 X0 Y0\nG2 X10.0000002 Y0 R5\n"),
        too_small(1, "R5")
    );
    assert_eq!(
        run_in(strict(), "G0 X0 Y0\nG2 X10 Y0 R4.999\n"),
        too_small(1, "R4.999")
    );
}

#[test]
fn n6_3_the_arc_tolerance() {
    // The built-in 0.002 accepts what nctab reports (N-6.3).
    assert_eq!(run("G0 X0 Y0\nG2 X10.0000002 Y0 R5\n"), NONE);
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 R4.999\n"), NONE);
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 R4.998\n"), NONE);
    assert_eq!(
        run("G0 X0 Y0\nG2 X10 Y0 R4.9979\n"),
        too_small(1, "R4.9979")
    );
    let wide = Dialect::fanuc_mill()
        .with_arc_tolerance(Units::Millimetre, decimal("0.5"))
        .unwrap();
    assert_eq!(run_in(wide, "G0 X0 Y0\nG2 X10 Y0 R4.5\n"), NONE);
}

#[test]
fn n5_1_step_6_the_arc_tolerance_of_the_lines_units() {
    // 0.0002 in inches: the excess 0.0002 is within it, 0.001 is not.
    assert_eq!(run("G20\nG0 X0 Y0\nG2 X10 Y0 R4.9998\n"), NONE);
    assert_eq!(
        run("G20\nG0 X0 Y0\nG2 X10 Y0 R4.999\n"),
        too_small(2, "R4.999")
    );
    // The same line in millimetres is within 0.002.
    assert_eq!(run("G21\nG0 X0 Y0\nG2 X10 Y0 R4.999\n"), NONE);
    // A tolerance set for inches only.
    let wide = Dialect::fanuc_mill()
        .with_arc_tolerance(Units::Inch, decimal("0.5"))
        .unwrap();
    assert_eq!(
        run_in(wide.clone(), "G20\nG0 X0 Y0\nG2 X10 Y0 R4.5\n"),
        NONE
    );
    assert_eq!(
        run_in(wide, "G0 X0 Y0\nG2 X10 Y0 R4.5\n"),
        too_small(1, "R4.5")
    );
}

#[test]
fn n6_2_radius_with_an_expression() {
    // nctab reports a mismatch of 10.0000 here.
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 R#1\n"), NONE);
    assert_eq!(run("G0 X1 Y1\nG2 X1 Y1 R#1\n"), NONE);
}

#[test]
fn n6_1_radius_out_of_range() {
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 R99999999999999999999999\n"), NONE);
}

// ------------------------------------------------------------ steps 7 and 8

#[test]
fn n5_1_step_8_radius_mismatch() {
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 I5 J0\n"), NONE);
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 I5.1\n"), mismatch(1, "0.2000"));
    // A missing word is 0.
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 J5\n"), mismatch(1, "6.1803"));
    // √13 − √2.
    assert_eq!(run("G0 X0 Y0\nG2 X3 Y4 I1 J1\n"), mismatch(1, "2.1913"));
    // The first word of an address.
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 I5 I6\n"), NONE);
}

#[test]
fn n5_1_step_8_compared_exactly() {
    // 5.0015 − 4.9985 is the tolerance itself.
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 I5.0015\n"), NONE);
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 I5.00151\n"), mismatch(1, "0.0030"));
    // Radii of 10^12, beyond the precision of an f64 in their difference.
    assert_eq!(
        run("G0 X0 Y0\nG2 X2000000000000 Y0 I1000000000000.0015\n"),
        NONE
    );
    assert_eq!(
        run("G0 X0 Y0\nG2 X2000000000000 Y0 I1000000000000.00151\n"),
        mismatch(1, "0.0030")
    );
}

#[test]
fn n5_1_step_8_ties_to_even() {
    // Differences of exactly 0.00325 and 0.00335.
    assert_eq!(
        run("G0 X0 Y0\nG2 X10 Y0 I5.001625\n"),
        mismatch(1, "0.0032")
    );
    assert_eq!(
        run("G0 X0 Y0\nG2 X10 Y0 I5.001675\n"),
        mismatch(1, "0.0034")
    );
}

#[test]
fn n5_1_step_8_irrational_radii_near_a_boundary() {
    // From (0, 0) to (1, 1) about (1, 0): r₀ = 1, r₁ = 1. About (0.5, 0):
    // r₀ = 0.5, r₁ = √1.25 = 1.1180339887…, a difference of 0.61803398874…
    assert_eq!(run("G0 X0 Y0\nG2 X1 Y1 I0.5\n"), mismatch(1, "0.6180"));
    // r₀ = √2 = 1.41421356237…, r₁ = 2: 0.58578643762…
    assert_eq!(run("G0 X1 Y1\nG2 X2 Y0 I-1 J-1\n"), mismatch(1, "0.5858"));
}

#[test]
fn n5_1_the_radius_tolerance() {
    let loose = Dialect::fanuc_mill()
        .with_radius_tolerance(Units::Millimetre, decimal("0.2"))
        .unwrap();
    assert_eq!(run_in(loose.clone(), "G0 X0 Y0\nG2 X10 Y0 I5.1\n"), NONE);
    assert_eq!(
        run_in(loose, "G0 X0 Y0\nG2 X10 Y0 I5.1001\n"),
        mismatch_beyond(1, "0.2002", "0.2")
    );
    let exact = Dialect::fanuc_mill()
        .with_radius_tolerance(Units::Millimetre, decimal("0"))
        .unwrap();
    assert_eq!(run_in(exact.clone(), "G0 X0 Y0\nG2 X10 Y0 I5\n"), NONE);
    assert_eq!(
        run_in(exact, "G0 X0 Y0\nG2 X10 Y0 I5.00001\n"),
        mismatch_beyond(1, "0.0000", "0")
    );
}

#[test]
fn n5_1_step_8_one_decimal_more_than_the_tolerance() {
    // 5 decimals for a tolerance of 4, as written: 0.0030 is not 0.003.
    let fine = Dialect::fanuc_mill()
        .with_radius_tolerance(Units::Millimetre, decimal("0.0030"))
        .unwrap();
    assert_eq!(
        run_in(fine, "G0 X0 Y0\nG2 X10 Y0 I5.001503\n"),
        mismatch_beyond(1, "0.00301", "0.0030")
    );
    // At most 12 decimals.
    let finest = Dialect::fanuc_mill()
        .with_radius_tolerance(Units::Millimetre, decimal("0.00000000000001"))
        .unwrap();
    assert_eq!(
        run_in(finest, "G0 X0 Y0\nG2 X10 Y0 I5.0000000000001\n"),
        mismatch_beyond(1, "0.000000000000", "0.00000000000001")
    );
}

#[test]
fn n5_1_step_8_the_radius_tolerance_of_the_lines_units() {
    // 0.0003 in inches: radii of 5.00015 and 4.99985 are within it; the
    // difference has 5 decimals.
    assert_eq!(run("G20\nG0 X0 Y0\nG2 X10 Y0 I5.00015\n"), NONE);
    assert_eq!(
        run("G20\nG0 X0 Y0\nG2 X10 Y0 I5.0002\n"),
        mismatch_beyond(2, "0.00040", "0.0003")
    );
    // The same line in millimetres is within 0.003.
    assert_eq!(run("G21\nG0 X0 Y0\nG2 X10 Y0 I5.0002\n"), NONE);
    // In the units a code sets on the line itself.
    assert_eq!(
        run("G0 X0 Y0\nG20 G2 X10 Y0 I5.0002\n"),
        mismatch_beyond(1, "0.00040", "0.0003")
    );
}

#[test]
fn n5_1_step_7_a_centre_word_without_a_number() {
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 I#1\n"), NONE);
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 I5 J#1\n"), NONE);
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 I99999999999999999999999\n"), NONE);
}

#[test]
fn n5_1_step_8_a_centre_that_does_not_fit() {
    assert_eq!(run("G0 X1 Y0\nG2 X10 Y0 I999999999999999999\n"), NONE);
}

#[test]
fn n5_1_step_8_absolute_centres() {
    let absolute = || Dialect::fanuc_mill().with_absolute_arc_centres(true);
    assert_eq!(run_in(absolute(), "G0 X0 Y0\nG2 X10 Y0 I5 J0\n"), NONE);
    assert_eq!(
        run_in(absolute(), "G0 X2 Y0\nG2 X12 Y0 I5\n"),
        mismatch(1, "4.0000")
    );
    assert_eq!(run_in(absolute(), "G0 X2 Y0\nG2 X12 Y0 I7\n"), NONE);
}

// --------------------------------------------------------- planes and lines

#[test]
fn n5_1_the_planes_centre_words() {
    // G18: `u` is Z (K), `v` is X (I).
    assert_eq!(run("G18\nG0 X0 Z0\nG2 X10 Z0 I5\n"), NONE);
    assert_eq!(run("G18\nG0 X0 Z0\nG2 X10 Z0 K5\n"), mismatch(2, "6.1803"));
    assert_eq!(
        run("G18\nG0 X0 Z0\nG2 X10 Z0 J5\n"),
        one(2, "arc-no-center", NEITHER)
    );
    // G19: `u` is Y (J), `v` is Z (K).
    assert_eq!(
        run("G19\nG0 Y0 Z0\nG3 Y10 Z0 J5.1\n"),
        mismatch(2, "0.2000")
    );
}

#[test]
fn n5_1_only_motion_lines_in_an_arc_mode() {
    assert_eq!(run("G0 X0 Y0\nG2 X10 Y0 R5 F100\nF200\nM3\n"), NONE);
    assert_eq!(run("G0 X0 Y0\nG1 X10 Y0 I5 R5\n"), NONE);
    // The mode carries to the next motion lines.
    assert_eq!(
        run("G0 X0 Y0\nG2 X10 Y0 R5\nX0\nX10 Y0 I3\n"),
        [one(2, "arc-no-center", NEITHER), mismatch(3, "4.0000"),].concat()
    );
}

#[test]
fn n5_1_at_most_one_diagnostic_per_line() {
    // Both words, and a full circle, and too small: the first step only.
    assert_eq!(
        run("G0 X1 Y1\nG2 X1 Y1 R0.1 I5\n"),
        one(1, "arc-r-and-ijk", BOTH)
    );
}

// ------------------------------------------------------- the rule and N-2.4

#[test]
fn n5_rule_codes_and_place() {
    assert_eq!(
        ArcProblems::default().codes(),
        [
            "arc-r-and-ijk",
            "arc-no-center",
            "arc-r-full-circle",
            "arc-r-too-small",
            "arc-radius-mismatch",
        ]
    );
    let codes: Vec<_> = Lint::new().codes().collect();
    let at = |code| codes.iter().position(|&c| c == code).unwrap();
    assert_eq!(at("arc-r-and-ijk"), at("missing-delimiter") + 1);
    assert_eq!(at("cycle-without-cancel"), at("arc-radius-mismatch") + 1);
}

#[test]
fn n2_4_only_the_chosen_arc_codes() {
    let program = Program::new(
        "G0 X0 Y0\nG2 X10 Y0 R5 I5\nG2 X0 Y0\nG2 X10 Y0 I5.1\n",
        Dialect::fanuc_mill(),
    )
    .unwrap();
    let summary = Lint::new()
        .only(["arc-no-center", "arc-radius-mismatch"])
        .run(&program);
    let found: Vec<_> = summary
        .diagnostics()
        .iter()
        .map(|d| (d.line(), d.code()))
        .collect();
    assert_eq!(
        found,
        [(Some(2), "arc-no-center"), (Some(3), "arc-radius-mismatch")]
    );
}
