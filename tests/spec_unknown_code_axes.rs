//! The axis words beside a `G` code the dialect does not know (M-2.6, issue
//! #92): they may be a move, a centre, a setting or arguments, and nclex does
//! not guess.
#![cfg(feature = "state")]

use nclex::dialect::{Code, Dialect};
use nclex::modal::Effect;
use nclex::number::Decimal;
use nclex::path::path_lengths;
use nclex::program::Program;
use nclex::state::{State, states};

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// The state at the last line of `text`.
fn last(text: &str, dialect: &Dialect) -> State {
    let program = Program::new(text, dialect.clone()).unwrap();
    states(&program).last().unwrap().1
}

/// `X`, `Y` and `Z` after `line`, from X5 Y6 Z7 in `G0`; `?` for unknown.
fn after(line: &str, dialect: &Dialect) -> String {
    let state = last(&format!("G0 X5. Y6. Z7.\n{line}"), dialect);
    let of = |axis| {
        state
            .position(axis)
            .map_or_else(|| "?".to_owned(), |value| value.to_string())
    };
    format!("{} {} {}", of('X'), of('Y'), of('Z'))
}

/// `fanuc-mill` with the entry `effects` for a `G` code.
fn with(code: &str, effects: &[Effect]) -> Dialect {
    let entry = effects.iter().fold(Code::new(), |entry, &effect| {
        entry.with_effect(effect).unwrap()
    });
    Dialect::fanuc_mill()
        .with_code('G', dec(code), entry)
        .unwrap()
}

#[test]
fn the_axes_it_names_are_unknown() {
    // Codes that none of the dialects knows, whole and with a fraction, with
    // table slots and without.
    for dialect in [
        Dialect::fanuc_mill(),
        Dialect::haas_mill(),
        Dialect::siemens_iso(),
        Dialect::generic_iso(),
        Dialect::fanuc_turn(),
    ] {
        for code in ["G120", "g0120", "G999", "G70000", "G3.7", "G-1"] {
            let at = format!("{} {code}", dialect.name());
            assert_eq!(after(&format!("{code} X0 Y0"), &dialect), "? ? 7", "{at}");
            assert_eq!(after(&format!("Z0 {code}"), &dialect), "5 6 ?", "{at}");
            assert_eq!(after(&format!("{code} X#1"), &dialect), "? 6 7", "{at}");
            // The rest of the line is read as ever, and so is the next move.
            assert_eq!(
                after(&format!("{code} X0 Y0\nX1. Y2."), &dialect),
                "1 2 7",
                "{at}"
            );
        }
    }
}

#[test]
fn without_axis_words_it_changes_no_position() {
    let fanuc = Dialect::fanuc_mill();
    assert_eq!(after("G120", &fanuc), "5 6 7");
    assert_eq!(after("G120 P5 R2", &fanuc), "5 6 7");
    assert_eq!(after("G120\nX1.", &fanuc), "1 6 7");
}

/// `G0 G54.1 P1 X1`: the motion of the line takes the axis words, whichever
/// of the two comes first.
#[test]
fn a_motion_of_the_same_line_takes_the_axis_words() {
    let fanuc = Dialect::fanuc_mill();
    for line in [
        "G0 G120 X1. Y2.",
        "G120 X1. Y2. G0",
        "X1. G120 Y2. G1 F100.",
        "G120 G2 X1. Y2. I1. J1.",
        "G120 G81 X1. Y2. R1. F100.",
        "G91 G0 G120 X-4. Y-4.",
    ] {
        assert_eq!(after(line, &fanuc), "1 2 7", "{line}");
    }
    // The end of a cycle is no motion, and a mode of an earlier line is not
    // of this one.
    assert_eq!(after("G80 G120 X1. Y2.", &fanuc), "? ? 7");
    assert_eq!(after("G1\nG120 X1. Y2.", &fanuc), "? ? 7");
    assert_eq!(after("G81 Z1. R1. F100.\nG120 X1.", &fanuc), "? 6 1");
}

/// A code whose effect says what the axis words are decides, as before.
#[test]
fn a_code_that_takes_the_axis_words_decides() {
    let fanuc = Dialect::fanuc_mill();
    for (line, expected) in [
        ("G52 G120 X0 Y0", "5 6 7"),
        ("G120 G52 X0 Y0", "5 6 7"),
        ("G92 G120 X0 Y0", "0 0 7"),
        ("G28 G120 X0", "? 6 7"),
        ("G65 P1 G120 X0", "? ? ?"),
    ] {
        assert_eq!(after(line, &fanuc), expected, "{line}");
    }
    // The effect of the cycle in force is of its lines, not of this code.
    let turn = Dialect::fanuc_turn();
    assert_eq!(after("G90 X1. Z1. F0.2\nX2.", &turn), "5 6 7");
    assert_eq!(after("G90 X1. Z1. F0.2\nG120 X2.", &turn), "? 6 7");
}

#[test]
fn in_incremental_mode_it_stays_unknown_until_an_absolute_move() {
    let fanuc = Dialect::fanuc_mill();
    assert_eq!(after("G91\nG120 X1.\nX1. Y1.", &fanuc), "? 7 7");
    assert_eq!(after("G91\nG120 X1.\nX1. Y1.\nG90 X3.", &fanuc), "3 7 7");
    // An incremental address of a lathe names its axis (D-1.7).
    let turn = Dialect::fanuc_turn();
    assert_eq!(after("G120 U1.", &turn), "? 6 7");
    assert_eq!(after("G0 G120 U1.", &turn), "6 6 7");
}

/// What the rule leaves as it was (the known limits of M-2.6).
#[test]
fn other_words_that_are_not_known_change_nothing() {
    let fanuc = Dialect::fanuc_mill();
    assert_eq!(after("X1. M150", &fanuc), "1 6 7");
    assert_eq!(after("M150.5 X1.", &fanuc), "1 6 7");
    assert_eq!(after("G#1 X1.", &fanuc), "1 6 7");
}

/// The dialect says whether its table lists every code, and what a code is.
#[test]
fn the_dialect_decides() {
    let open = Dialect::fanuc_mill()
        .with_complete_table('G', false)
        .unwrap();
    assert_eq!(after("G120 X0 Y0", &open), "0 0 7");
    let open_m = Dialect::fanuc_mill()
        .with_complete_table('M', false)
        .unwrap();
    assert_eq!(after("G120 X0 Y0", &open_m), "? ? 7");
    for (effects, expected) in [
        (&[][..], "0 0 7"),
        (&[Effect::NoMove], "5 6 7"),
        (&[Effect::Call], "? ? ?"),
        (&[Effect::Coolant(true)], "0 0 7"),
    ] {
        for code in ["120", "68.2", "999"] {
            let dialect = with(code, effects);
            let line = format!("G{code} X0 Y0");
            assert_eq!(after(&line, &dialect), expected, "{line} {effects:?}");
        }
    }
    // A code the dialect knew and was told to forget.
    let without = Dialect::fanuc_mill().without_code('G', dec("52")).unwrap();
    assert_eq!(after("G52 X0 Y0", &without), "? ? 7");
}

/// The line is a motion line as before (M-2.7), so a length that may be
/// missing is counted.
#[test]
fn its_length_and_the_next_are_unmeasured() {
    let text = "G0 X0. Y0.\nX3. Y4.\nG120 X9. Y9.\nX3. Y4.\nX0. Y0.";
    let program = Program::new(text, Dialect::fanuc_mill()).unwrap();
    let moves: Vec<_> = states(&program).map(|(_, state)| state.moves()).collect();
    assert_eq!(moves, [true; 5]);
    let lengths = path_lengths(&program, 3);
    assert_eq!(lengths.total(), dec("10"));
    assert_eq!((lengths.measured(), lengths.unmeasured()), (2, 3));
}

#[cfg(feature = "lint")]
mod lint {
    use super::with;
    use nclex::dialect::Dialect;
    use nclex::lint::{Diagnostic, lint};
    use nclex::modal::Effect;
    use nclex::program::Program;

    /// The codes lint gives the lines `body`, after a move to X5 Y0 Z3.
    fn found(body: &str, dialect: &Dialect) -> Vec<&'static str> {
        let text = format!(
            "%\nO1\nG21 G90 G17 G94 G54\nM3 S1000\nG0 X5. Y0. Z5.\nG1 Z3. F1200.\n{body}\nM30\n%\n"
        );
        let program = Program::new(text, dialect.clone()).unwrap();
        lint(&program)
            .diagnostics()
            .iter()
            .map(Diagnostic::code)
            .collect()
    }

    const ARC: &str = "G3 X0. Y5. I-5. J0. F1200.";

    /// The lines of issue #92 with a code outside the profiles.
    #[test]
    fn a_right_arc_after_it_is_no_error() {
        for dialect in [Dialect::fanuc_mill(), Dialect::haas_mill()] {
            for line in ["G50.1 X0 Y0", "G51.1 X0", "G92.1 X0 Y0", "G100 X0 Y0"] {
                assert_eq!(
                    found(&format!("{line}\n{ARC}"), &dialect),
                    ["unknown-code"],
                    "{} {line}",
                    dialect.name()
                );
            }
        }
        // Once the dialect says what the code is, there is nothing to report.
        let shop = with("51.1", &[Effect::NoMove]);
        assert_eq!(found(&format!("G51.1 X0\n{ARC}"), &shop), [""; 0]);
    }

    /// A wrong arc is still found where the axis words are of a motion.
    #[test]
    fn a_wrong_arc_beside_or_after_it_is_still_an_error() {
        let fanuc = Dialect::fanuc_mill();
        let wrong = "G3 X0. Y9. I-5. J0.";
        assert_eq!(
            found(&format!("G0 G187 P1 X5. Y0.\n{wrong}"), &fanuc),
            ["unknown-code", "arc-radius-mismatch"]
        );
        assert_eq!(
            found("G3 G187 X0. Y9. I-5. J0.", &fanuc),
            ["arc-radius-mismatch", "unknown-code"]
        );
        assert_eq!(
            found(&format!("G187 P1\n{wrong}"), &fanuc),
            ["unknown-code", "arc-radius-mismatch"]
        );
        assert_eq!(
            found(&format!("G100 X0 Y0\nG0 X5. Y0.\n{wrong}"), &fanuc),
            ["unknown-code", "arc-radius-mismatch"]
        );
    }
}
