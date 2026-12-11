//! Lint specification, section 7: rules beyond nctab (N-7).
#![cfg(feature = "lint")]

use nclex::dialect::{Code, Dialect};
use nclex::lint::{AxisWordsConflict, Diagnostic, Lint, ModalGroupConflict, Rule, Severity};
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
        "G4 G65 P1",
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
    assert_eq!(Lint::new().codes().last(), Some("axis-words-conflict"));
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
