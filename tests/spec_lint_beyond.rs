//! Lint specification, section 7: rules beyond nctab (N-7).
#![cfg(feature = "lint")]

use nclex::dialect::{Code, Dialect};
use nclex::lint::{
    ArcProblems, AxisWordsConflict, Category, Diagnostic, ImpliedPoint, Lint, ModalGroupConflict,
    Rule, Severity, TooManyMCodes, ZeroRadiusArc,
};
use nclex::modal::{Effect, Spindle};
use nclex::program::Program;

/// `(line, severity, code, message)` of every diagnostic, by value.
type Found = Vec<(Option<usize>, Severity, String, String)>;

fn run_in(rule: impl Rule + 'static, dialect: Dialect, source: &str) -> Found {
    let program = Program::new(source, dialect).unwrap();
    Lint::empty()
        .with_rule(rule)
        .run(&program)
        .diagnostics()
        .iter()
        .map(|d| {
            (
                d.line(),
                d.severity(),
                d.code().to_owned(),
                d.message().to_owned(),
            )
        })
        .collect()
}

/// The messages of `ModalGroupConflict` on `source` under `fanuc-mill`.
fn conflicts(source: &str) -> Vec<String> {
    run_in(ModalGroupConflict::default(), Dialect::fanuc_mill(), source)
        .into_iter()
        .map(|(.., message)| message)
        .collect()
}

// --------------------------------------------------------------------- N-7.1

#[test]
fn n7_1_two_codes_of_one_group() {
    assert_eq!(
        run_in(
            ModalGroupConflict::default(),
            Dialect::fanuc_mill(),
            "G90 X1\nG0 G1 X1\n"
        ),
        vec![(
            Some(1),
            Severity::Warning,
            "modal-group-conflict".to_owned(),
            "G0 and G1 are both in modal group motion".to_owned(),
        )]
    );
    assert_eq!(
        conflicts("G90 G91 X1"),
        ["G90 and G91 are both in modal group distance"]
    );
    assert_eq!(
        conflicts("G17 G18"),
        ["G17 and G18 are both in modal group plane"]
    );
    assert_eq!(
        conflicts("G41 G42 D1"),
        ["G41 and G42 are both in modal group compensation"]
    );
    assert_eq!(
        conflicts("G20 G21"),
        ["G20 and G21 are both in modal group units"]
    );
    assert_eq!(
        conflicts("G94 G95"),
        ["G94 and G95 are both in modal group feed mode"]
    );
    assert_eq!(
        conflicts("G81 G83 Z-1 R1"),
        ["G81 and G83 are both in modal group motion"]
    );
    assert_eq!(
        conflicts("G4 G65 P1"),
        ["G4 and G65 are both in modal group axis words"]
    );
    // The words' own texts.
    assert_eq!(
        conflicts("g00 G01.0 X1"),
        ["g00 and G01.0 are both in modal group motion"]
    );
}

#[test]
fn n7_1_one_per_group_in_the_order_of_the_second_word() {
    assert_eq!(
        conflicts("G90 G0 G17 G1 G2 G91 G18 X1"),
        [
            "G0 and G1 are both in modal group motion",
            "G90 and G91 are both in modal group distance",
            "G17 and G18 are both in modal group plane",
        ]
    );
}

#[test]
fn n7_1_no_conflict() {
    for source in [
        // Different groups.
        "G90 G0 G17 G40 G21 G94 X1",
        "G91 G28 Z0",
        // `cancel-cycle` conflicts with nothing.
        "G80 G0 Z50",
        "G0 G80 Z50",
        "G81 G80",
        // The same code, and the same effect.
        "G1 G01 X1",
        "G1 G1.0 X1",
        "G28 G30 Z0",
        // Codes without effects, unknown codes, and words without a number.
        "G54 G64 X1",
        "G1 G77 X1",
        "G1 G#1 X1",
        "G1 G1.5 X1",
        // `M` words are not judged here.
        "M3 M5",
        // A comment is no word.
        "G0 (G1) X1",
    ] {
        assert_eq!(conflicts(source), Vec::<String>::new(), "{source:?}");
    }
}

#[test]
fn n7_1_the_dialects_effects() {
    // A `G` code given a spindle effect conflicts with another one.
    let dialect = Dialect::fanuc_mill()
        .with_code(
            'G',
            "200".parse().unwrap(),
            Code::new()
                .with_effect(Effect::Spindle(Spindle::Clockwise))
                .unwrap(),
        )
        .unwrap()
        .with_code(
            'G',
            "201".parse().unwrap(),
            Code::new()
                .with_effect(Effect::Spindle(Spindle::Stopped))
                .unwrap(),
        )
        .unwrap();
    let found = run_in(ModalGroupConflict::default(), dialect, "G200 G201\n");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].3, "G200 and G201 are both in modal group spindle");
    // Without its effects a code conflicts with nothing.
    let dialect = Dialect::fanuc_mill()
        .without_code('G', "1".parse().unwrap())
        .unwrap();
    assert_eq!(
        run_in(ModalGroupConflict::default(), dialect, "G0 G1 X1\n"),
        Found::new()
    );
}

#[test]
fn n7_1_many_codes_on_a_line() {
    assert_eq!(
        conflicts("G17 G21 G40 G49 G54 G80 G90 G94 G98 G0 G43 H1 G1 Z5"),
        [
            "G49 and G43 are both in modal group length compensation",
            "G0 and G1 are both in modal group motion"
        ]
    );
}

#[test]
fn n7_rules_run_by_default() {
    let program = Program::new("%\nG0 G1 X1\nG1 G28 X0\nM30\n%\n", Dialect::fanuc_mill()).unwrap();
    let codes: Vec<_> = nclex::lint::lint(&program)
        .diagnostics()
        .iter()
        .map(Diagnostic::code)
        .collect();
    assert!(codes.contains(&"modal-group-conflict"), "{codes:?}");
    assert!(codes.contains(&"axis-words-conflict"), "{codes:?}");
    assert_eq!(Lint::new().codes().last(), Some("number-without-point"));
}

// --------------------------------------------------------------------- N-7.2

/// The messages of `AxisWordsConflict` on `source` under `fanuc-mill`.
fn axis_conflicts(source: &str) -> Vec<String> {
    run_in(AxisWordsConflict::default(), Dialect::fanuc_mill(), source)
        .into_iter()
        .map(|(.., message)| message)
        .collect()
}

#[test]
fn n7_2_a_motion_and_a_reference_return() {
    assert_eq!(
        run_in(
            AxisWordsConflict::default(),
            Dialect::fanuc_mill(),
            "G90\nG1 G28 X0\n"
        ),
        vec![(
            Some(1),
            Severity::Warning,
            "axis-words-conflict".to_owned(),
            "G1 and G28 both take the axis words".to_owned(),
        )]
    );
    // In the order of the line, with the words' own texts.
    assert_eq!(
        axis_conflicts("G91 G30 g01 Z0"),
        ["G30 and g01 both take the axis words"]
    );
    assert_eq!(
        axis_conflicts("G81 G28 Z0 R1"),
        ["G81 and G28 both take the axis words"]
    );
    assert_eq!(
        axis_conflicts("G2 G28 X0 I1"),
        ["G2 and G28 both take the axis words"]
    );
}

#[test]
fn n7_2_a_motion_and_another_code_of_the_axis_words_group() {
    // `G4` `no-move`, `G65` `call`, `G92` `set-position` (D-1.4).
    let dialect = [
        ("4", Effect::NoMove),
        ("65", Effect::Call),
        ("92", Effect::SetPosition),
    ]
    .into_iter()
    .fold(Dialect::fanuc_mill(), |dialect, (code, effect)| {
        let entry = Code::new().with_effect(effect).unwrap();
        dialect
            .with_code('G', code.parse().unwrap(), entry)
            .unwrap()
    });
    let found = |source: &str| -> Vec<String> {
        run_in(
            AxisWordsConflict::default(),
            dialect.clone(),
            &format!("{source}\n"),
        )
        .into_iter()
        .map(|(.., message)| message)
        .collect()
    };
    assert_eq!(found("G1 G4 X2."), ["G1 and G4 both take the axis words"]);
    assert_eq!(
        found("G65 G2 X1 R1 P1"),
        ["G65 and G2 both take the axis words"]
    );
    assert_eq!(found("G1 G92 X0"), ["G1 and G92 both take the axis words"]);
    // Beside a rapid, or without an axis word, no conflict.
    assert_eq!(found("G0 G92 X0"), Vec::<String>::new());
    assert_eq!(found("G1 G65 P1"), Vec::<String>::new());
}

#[test]
fn n7_2_one_per_line() {
    assert_eq!(
        axis_conflicts("G1 G28 G0 G30 X0 Y0"),
        ["G1 and G28 both take the axis words"]
    );
    // The first word that pairs with an earlier one names the pair.
    assert_eq!(
        axis_conflicts("G28 G30 G1 X0"),
        ["G28 and G1 both take the axis words"]
    );
}

#[test]
fn n7_2_no_conflict() {
    for source in [
        // Without an axis word.
        "G1 G28",
        "G1 G28 F100",
        // One of the two kinds only.
        "G91 G28 Z0",
        "G28 G30 Z0",
        "G0 G1 X1",
        "G90 G0 G54 X1 Y1",
        // A rapid beside a reference return, as posts write it: the return
        // is at rapid either way.
        "G91 G0 G28 Z0",
        "G28 G91 G0 Z0",
        "G0 G28 X0 Y0",
        // `cancel-cycle` is no motion here.
        "G80 G28 Z0",
        // Words without effects, without a whole number, or not `G`.
        "G1.5 G28 Z0",
        "G#1 G28 Z0",
        "G28 M1 Z0",
        // A comment is no word.
        "G28 (G0) Z0",
    ] {
        assert_eq!(axis_conflicts(source), Vec::<String>::new(), "{source:?}");
    }
}

#[test]
fn n7_2_the_dialects_axes_and_effects() {
    // `A` is an axis of `fanuc-mill`, `U` is not.
    assert_eq!(
        axis_conflicts("G1 G28 A0"),
        ["G1 and G28 both take the axis words"]
    );
    assert_eq!(axis_conflicts("G1 G28 U0"), Vec::<String>::new());
    // A code the dialect gives no effects takes nothing.
    let dialect = Dialect::fanuc_mill()
        .without_code('G', "28".parse().unwrap())
        .unwrap();
    assert_eq!(
        run_in(AxisWordsConflict::default(), dialect, "G1 G28 X0\n"),
        Found::new()
    );
}

#[test]
fn n7_2_many_codes_on_a_line() {
    assert_eq!(
        axis_conflicts("G17 G21 G40 G49 G80 G90 G94 G98 G54 G1 G28 Z0"),
        ["G1 and G28 both take the axis words"]
    );
}

// --------------------------------------------------------------------- N-7.3

/// The lines of the warnings of `ZeroRadiusArc` on `source` under `dialect`;
/// each must be `arc-zero-radius`, `arc has zero radius`.
fn zero_radius_in(dialect: Dialect, source: &str) -> Vec<usize> {
    run_in(ZeroRadiusArc::default(), dialect, source)
        .into_iter()
        .map(|(line, severity, code, message)| {
            assert_eq!(
                (severity, code.as_str(), message.as_str()),
                (Severity::Warning, "arc-zero-radius", "arc has zero radius"),
                "{source:?}"
            );
            line.unwrap()
        })
        .collect()
}

fn zero_radius(source: &str) -> Vec<usize> {
    zero_radius_in(Dialect::fanuc_mill(), source)
}

#[test]
fn n7_3_the_centre_at_the_start_or_the_end() {
    // Centre words left at zero: centre, start and end are one point.
    assert_eq!(zero_radius("G0 X10 Y0\nG2 X10 Y0 I0 J0\n"), [1]);
    assert_eq!(zero_radius("G0 X10 Y0\nG3 X10 Y0 I0\n"), [1]);
    // A missing centre word is 0 (M-4.6).
    assert_eq!(zero_radius("G0 X5 Y5\nG2 X5 Y5 J0\n"), [1]);
    // The centre at the start, the end within the radius tolerance (0.003 mm).
    assert_eq!(zero_radius("G0 X0 Y0\nG3 X0.003 Y0 I0 J0\n"), [1]);
    // The centre at the end, the start within it.
    assert_eq!(zero_radius("G0 X0 Y0\nG2 X0.003 Y0 I0.003\n"), [1]);
    // A helix: only the plane counts.
    assert_eq!(zero_radius("G0 X0 Y0 Z0\nG2 X0 Y0 Z-5 I0 J0\n"), [1]);
    // Modal: a line of axis words in arc mode.
    assert_eq!(zero_radius("G0 X0 Y0\nG2 X0 Y0 I0 J0\nX0 Y0 I0\n"), [1, 2]);
}

#[test]
fn n7_3_the_plane_and_its_centre_words() {
    // ZX: the centre words are I and K; a J word is not one of them.
    assert_eq!(zero_radius("G18 G0 X0 Z0\nG2 X0 Z0 I0 K0\n"), [1]);
    assert_eq!(zero_radius("G18 G0 X0 Z0\nG2 X0 Z0 I0 J5\n"), [1]);
    assert_eq!(zero_radius("G19 G0 Y1 Z1\nG3 Y1 Z1 J0 K0\n"), [1]);
    // XY with only a centre word of another plane: no centre word of its own.
    assert_eq!(zero_radius("G0 X0 Y0\nG2 X0 Y0 K0\n"), Vec::<usize>::new());
}

#[test]
fn n7_3_absolute_centres() {
    let absolute = || Dialect::new("abs").unwrap().with_absolute_arc_centres(true);
    // The centre words are the centre itself (M-4.6).
    assert_eq!(
        zero_radius_in(absolute(), "G0 X3 Y4\nG2 X3 Y4 I3 J4\n"),
        [1]
    );
    // I0 J0 is the origin, five from the start: a full circle.
    assert_eq!(
        zero_radius_in(absolute(), "G0 X3 Y4\nG2 X3 Y4 I0 J0\n"),
        Vec::<usize>::new()
    );
}

#[test]
fn n7_3_not_a_zero_radius() {
    for source in [
        // A full circle, a half circle.
        "G0 X0 Y0\nG2 X0 Y0 I5\n",
        "G0 X0 Y0\nG2 X10 Y0 I5\n",
        // The radii differ by more than the tolerance: arc-radius-mismatch.
        "G0 X0 Y0\nG2 X0.004 Y0 I0 J0\n",
        "G0 X0 Y0\nG2 X10 Y0 I10\n",
        // R arcs: arc-r-full-circle and arc-r-too-small.
        "G0 X0 Y0\nG2 X0 Y0 R0\n",
        "G0 X0 Y0\nG2 X1 Y0 R0\n",
        // Both R and centre words, neither: N-5.1 steps 1 and 2.
        "G0 X0 Y0\nG2 X0 Y0 I0 R1\n",
        "G0 X0 Y0\nG2 X0 Y0\n",
        // The start unknown.
        "G2 X0 Y0 I0 J0\n",
        // A centre word without a number.
        "G0 X0 Y0\nG2 X0 Y0 I[#1] J0\n",
        "G0 X0 Y0\nG2 X0 Y0 I#1 J0\n",
        // Not an arc: a linear move with centre words, a line of no motion.
        "G0 X0 Y0\nG1 X0 Y0 I0 J0 F100\n",
        "G0 X0 Y0\nG2 X1 Y0 I0.5\nG4 P1\n",
    ] {
        assert_eq!(zero_radius(source), Vec::<usize>::new(), "{source:?}");
    }
}

#[test]
fn n7_3_the_radius_tolerance_of_the_lines_units() {
    // Inches: 0.0003.
    assert_eq!(zero_radius("G20 G0 X0 Y0\nG3 X0.0003 Y0 I0\n"), [1]);
    assert_eq!(
        zero_radius("G20 G0 X0 Y0\nG3 X0.0004 Y0 I0\n"),
        Vec::<usize>::new()
    );
    // The dialect's tolerance, compared exactly.
    let loose = Dialect::new("loose")
        .unwrap()
        .with_radius_tolerance(nclex::modal::Units::Millimetre, "0.5".parse().unwrap())
        .unwrap();
    assert_eq!(zero_radius_in(loose, "G0 X0 Y0\nG2 X0.3 Y0.4 I0\n"), [1]);
}

#[test]
fn n7_3_one_finding_per_line_with_arc_problems() {
    // ArcProblems reports nothing where ZeroRadiusArc warns, and the other way
    // round: never both on a line.
    let program = Program::new(
        "G0 X0 Y0\nG2 X0 Y0 I0 J0\nG2 X0.004 Y0 I0\nG2 X0.004 Y0 R0\n",
        Dialect::fanuc_mill(),
    )
    .unwrap();
    let found: Vec<_> = Lint::empty()
        .with_rule(ArcProblems::default())
        .with_rule(ZeroRadiusArc::default())
        .run(&program)
        .diagnostics()
        .iter()
        .map(|d| (d.line().unwrap(), d.code()))
        .collect();
    assert_eq!(
        found,
        [
            (1, "arc-zero-radius"),
            (2, "arc-radius-mismatch"),
            (3, "arc-r-full-circle")
        ]
    );
}

#[test]
fn n7_3_a_modal_rule_that_runs_by_default() {
    assert_eq!(ZeroRadiusArc::default().codes(), ["arc-zero-radius"]);
    assert_eq!(ZeroRadiusArc::default().category(), Category::Modal);
    let program = Program::new("G0 X0 Y0\nG2 X0 Y0 I0 J0\n", Dialect::fanuc_mill()).unwrap();
    let summary = nclex::lint::lint(&program);
    assert!(
        summary
            .diagnostics()
            .iter()
            .any(|d| d.code() == "arc-zero-radius" && d.line() == Some(1))
    );
    let only = Lint::new().only(["arc-zero-radius"]).run(&program);
    assert_eq!(only.diagnostics().len(), 1);
    assert_eq!(only.warnings(), 1);
}

// --------------------------------------------------------------------- N-7.4

/// A dialect that allows `n` M codes in a block.
fn allowing(n: u8) -> Dialect {
    Dialect::new("shop")
        .unwrap()
        .with_max_m_codes(core::num::NonZeroU8::new(n))
}

fn too_many_in(dialect: Dialect, source: &str) -> Found {
    run_in(TooManyMCodes::default(), dialect, source)
}

#[test]
fn n7_4_more_m_codes_than_the_dialect_allows() {
    assert_eq!(
        too_many_in(Dialect::generic_iso(), "G0 X1\nM3 M8 M7 M9 M5\n"),
        vec![(
            Some(1),
            Severity::Error,
            "too-many-m-codes".to_owned(),
            "5 M codes in a block; generic-iso allows at most 4".to_owned(),
        )]
    );
    assert_eq!(
        too_many_in(allowing(1), "M3 S1000 M8\n"),
        vec![(
            Some(0),
            Severity::Error,
            "too-many-m-codes".to_owned(),
            "2 M codes in a block; shop allows at most 1".to_owned(),
        )]
    );
}

#[test]
fn n7_4_every_m_word_counts_whatever_its_value() {
    let lines = |source: &str| -> Vec<usize> {
        too_many_in(allowing(1), source)
            .into_iter()
            .map(|(line, ..)| line.unwrap())
            .collect()
    };
    // Unknown codes, expressions, fractions, lower case, a block skipped.
    assert_eq!(lines("M999 M3\n"), [0]);
    assert_eq!(lines("M#1 M3\n"), [0]);
    assert_eq!(lines("M1.5 m3\n"), [0]);
    assert_eq!(lines("/M3 M8\n"), [0]);
    // One per line.
    assert_eq!(lines("M3 M8\nM9\nM5 M9 M30\n"), [0, 2]);
    // A word in a comment is no word (L-6), and each line is judged alone.
    assert_eq!(lines("M3 (M8)\n"), Vec::<usize>::new());
    assert_eq!(lines("M3 ;M8\n"), Vec::<usize>::new());
    assert_eq!(lines("M3\nM8\n"), Vec::<usize>::new());
}

#[test]
fn n7_4_the_count_is_exact_on_a_long_line() {
    let source = "M1 ".repeat(300) + "\n";
    let found = too_many_in(allowing(1), &source);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].3, "300 M codes in a block; shop allows at most 1");
}

#[test]
fn n7_4_no_limit_judges_no_line() {
    let source = "M3 M8 M7 M9 M5 M1 M0\n";
    for name in ["fanuc-mill", "fanuc-turn", "siemens-iso"] {
        let dialect = Dialect::built_in(name).unwrap();
        assert_eq!(too_many_in(dialect, source), Found::new(), "{name}");
    }
    assert_eq!(
        too_many_in(Dialect::generic_iso().with_max_m_codes(None), source),
        Found::new()
    );
    assert_eq!(too_many_in(allowing(4), "M3 M8 M7 M9\n"), Found::new());
}

#[test]
fn n7_4_a_structure_rule_that_runs_by_default() {
    assert_eq!(TooManyMCodes::default().codes(), ["too-many-m-codes"]);
    assert_eq!(TooManyMCodes::default().category(), Category::Structure);
    let program = Program::new("M3 M8 M7 M9 M5\n", Dialect::generic_iso()).unwrap();
    let summary = nclex::lint::lint(&program);
    assert!(
        summary
            .diagnostics()
            .iter()
            .any(|d| d.code() == "too-many-m-codes" && d.line() == Some(0))
    );
}

// --------------------------------------------------------------------- N-7.5

/// A dialect that names `addresses` for an implied point.
fn implied(addresses: &str) -> Dialect {
    Dialect::new("fanuc-shop")
        .unwrap()
        .with_implied_point(addresses.chars())
        .unwrap()
}

fn without_point_in(dialect: Dialect, source: &str) -> Found {
    run_in(ImpliedPoint::default(), dialect, source)
}

/// The texts named by the warnings of `source` under `implied("XYZ")`, with
/// their lines.
fn unpointed(source: &str) -> Vec<(usize, String)> {
    without_point_in(implied("XYZ"), source)
        .into_iter()
        .map(|(line, _, _, message)| {
            let text = message.split(' ').next().unwrap().to_owned();
            (line.unwrap(), text)
        })
        .collect()
}

#[test]
fn n7_5_a_number_without_a_point_on_a_named_address() {
    assert_eq!(
        without_point_in(implied("XYZ"), "G0 X10 Y2.5 Z0\n"),
        vec![(
            Some(0),
            Severity::Warning,
            "number-without-point".to_owned(),
            "X10 has no decimal point: fanuc-shop reads it in least input increments".to_owned(),
        )]
    );
}

#[test]
fn n7_5_one_warning_per_word_in_order() {
    assert_eq!(
        unpointed("G1 X10 Y-20 Z+3 F100\nG1 X1. Y2.\nZ5\n"),
        [
            (0, "X10".to_owned()),
            (0, "Y-20".to_owned()),
            (0, "Z+3".to_owned()),
            (2, "Z5".to_owned()),
        ]
    );
    // Lower case and leading zeros as written; a skipped block too.
    assert_eq!(
        unpointed("x010\n/Y7\n"),
        [(0, "x010".to_owned()), (1, "Y7".to_owned())]
    );
}

#[test]
fn n7_5_what_is_not_judged() {
    let none = Vec::<(usize, String)>::new();
    // A point, before or after the digits.
    assert_eq!(unpointed("X10. Y.5 Z-.25\n"), none);
    // Zero, however written.
    assert_eq!(unpointed("X0 Y00 Z-0\n"), none);
    // Expressions, numbers out of range, comments.
    assert_eq!(unpointed("X#1 Y[2+3]\n"), none);
    assert_eq!(unpointed("X1234567890123456789012\n"), none);
    assert_eq!(unpointed("G0 (X10) X1. ;Y20\n"), none);
    // Addresses the dialect does not name.
    assert_eq!(unpointed("G1 F100 S1200 T1 M3 A10\n"), none);
}

#[test]
fn n7_5_block_numbers_are_not_words() {
    let found = without_point_in(implied("NX"), "N10 X1.\nN20 X2\n");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].3,
        "X2 has no decimal point: fanuc-shop reads it in least input increments"
    );
}

#[test]
fn n7_5_a_dialect_naming_no_address_judges_no_word() {
    for name in Dialect::BUILT_IN {
        let dialect = Dialect::built_in(name).unwrap();
        assert_eq!(
            without_point_in(dialect, "G1 X10 Y20 Z30 F100\n"),
            Found::new()
        );
    }
}

#[test]
fn n7_5_a_syntax_rule_that_runs_by_default() {
    assert_eq!(ImpliedPoint::default().codes(), ["number-without-point"]);
    assert_eq!(ImpliedPoint::default().category(), Category::Syntax);
    let program = Program::new("G0 X10\n", implied("X")).unwrap();
    let summary = nclex::lint::lint(&program);
    assert!(
        summary
            .diagnostics()
            .iter()
            .any(|d| d.code() == "number-without-point" && d.line() == Some(0))
    );
}
