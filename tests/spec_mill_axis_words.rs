//! The `G` codes of the revisions 6 of `fanuc-mill` and `haas-mill` (D-5.1,
//! issue #92): `G68`, `G51` and `G66`, whose axis words are a centre or
//! arguments, `G31` and `G47`, after which the program does not say where the
//! tool is, and the additional coordinate systems `G54.1` and `G110` to
//! `G129`.
#![cfg(feature = "state")]

use nclex::dialect::Dialect;
use nclex::number::Decimal;
use nclex::program::Program;
use nclex::state::{State, states};

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn mills() -> [Dialect; 2] {
    [Dialect::fanuc_mill(), Dialect::haas_mill()]
}

fn last(text: &str, dialect: &Dialect) -> State {
    let program = Program::new(text, dialect.clone()).unwrap();
    states(&program).last().unwrap().1
}

/// `X`, `Y` and `Z` after `lines`, from X5 Y6 Z7 in `G0`; `?` for unknown.
fn after(lines: &str, dialect: &Dialect) -> String {
    let state = last(&format!("G0 X5. Y6. Z7.\n{lines}"), dialect);
    let of = |axis| {
        state
            .position(axis)
            .map_or_else(|| "?".to_owned(), |value| value.to_string())
    };
    format!("{} {} {}", of('X'), of('Y'), of('Z'))
}

/// The axis words of a rotation and of a scaling are their centre, an
/// absolute one in incremental mode too.
#[test]
fn a_rotation_and_a_scaling_move_no_axis() {
    for dialect in mills() {
        for line in [
            "G68 X0 Y0 R0",
            "G68 X0 Y0 R45.",
            "G17 G68 X1. Y1. R-90.",
            "G90 G68 X0 Y0 Z0 I0 J0 K1 R45.",
            "G68 R45.",
            "G51 X0 Y0 P1",
            "G51 X0 Y0 Z0 I2. J2. K1.",
            "G51 P2.",
            "G69",
            "G50",
        ] {
            let at = format!("{} {line}", dialect.name());
            assert_eq!(after(line, &dialect), "5 6 7", "{at}");
            assert_eq!(after(&format!("G91\n{line}"), &dialect), "5 6 7", "{at}");
            let state = last(&format!("G0 X5.\n{line}"), &dialect);
            assert!(!state.moves(), "{at}");
            assert_eq!(
                after(&format!("{line}\nX1. Y2."), &dialect),
                "1 2 7",
                "{at}"
            );
        }
    }
}

/// `G54.1 Pn` selects a coordinate system, as `G54` does: beside it, an axis
/// word is a move in the mode in effect.
#[test]
fn an_additional_coordinate_system_is_known_in_fanuc_mill() {
    let fanuc = Dialect::fanuc_mill();
    let code = fanuc.code('G', dec("54.1")).unwrap();
    assert!(code.effects().is_empty());
    assert_eq!(after("G54.1 P1", &fanuc), "5 6 7");
    assert_eq!(after("G54.1 P1 X1. Y2.", &fanuc), "1 2 7");
    assert_eq!(after("G0 G54.1 P1 X1. Y2.", &fanuc), "1 2 7");
    assert_eq!(
        after("G54.1 P1 X1. Y2.", &fanuc),
        after("G54 X1. Y2.", &fanuc)
    );
}

/// `G110` to `G129` select the coordinate systems of `G154 P1` to `P20`.
#[test]
fn the_additional_coordinate_systems_of_haas_mill_are_known() {
    let haas = Dialect::haas_mill();
    let known = |code: i64| haas.code('G', Decimal::new(code, 0).unwrap());
    for code in 110..=129 {
        assert!(known(code).unwrap().effects().is_empty(), "G{code}");
        for (rest, expected) in [
            ("", "5 6 7"),
            (" X1. Y2.", "1 2 7"),
            (" G0 X1. Y2.", "1 2 7"),
        ] {
            assert_eq!(
                after(&format!("G{code}{rest}"), &haas),
                expected,
                "G{code}{rest}"
            );
        }
    }
    assert!(known(109).is_none() && known(130).is_none());
    assert_eq!(after("G154 P1 X1. Y2.", &haas), "1 2 7");
    // On another control they are codes of their own, or none.
    assert_eq!(after("G110 X1. Y2.", &Dialect::fanuc_mill()), "? ? 7");
}

/// `G31` moves until the probe signals, so its axes stop where the program
/// does not say; `G12` and `G13` end at their depth `Z`.
#[test]
fn a_probing_move_of_haas_mill_ends_at_no_known_point() {
    let haas = Dialect::haas_mill();
    assert_eq!(after("G31 Z-1. F10.", &haas), "5 6 ?");
    assert_eq!(after("G91 G31 Z-1. F10.", &haas), "5 6 ?");
    assert_eq!(after("G31 X1. Y2. F10. M75", &haas), "? ? 7");
    assert_eq!(after("G31 Z-1. F10.\nZ1.", &haas), "5 6 1");
    assert_eq!(after("G31 Z-1. F10.\nG91 Z1.", &haas), "5 6 ?");
    assert!(last("G0 Z5.\nG31 Z-1. F10.", &haas).moves());
    for line in ["G12 I0.75 F10. Z-1.2 D1", "G13 I0.3 K1.5 Q1. F10. Z-1.2 D1"] {
        assert_eq!(after(line, &haas), "5 6 -1.2", "{line}");
    }
}

/// The axis words of `G47` are the start of the text and the depth, and the
/// tool ends after the text.
#[test]
fn an_engraving_of_haas_mill_leaves_no_position() {
    let haas = Dialect::haas_mill();
    let line = "G47 P0 (TEXT) X2. Y2. I45. J0.5 R0.05 Z-0.005 F15. E10.";
    assert_eq!(after(line, &haas), "? ? ?");
    assert_eq!(after("G47 P0 (TEXT) J0.5", &haas), "? ? ?");
    assert_eq!(after(&format!("{line}\nG0 Z0.1\nX3."), &haas), "3 ? 0.1");
    assert!(!last(&format!("G0 X5.\n{line}"), &haas).moves());
}

/// `G66` keeps its axis words as arguments of the macro, which runs after the
/// moves that follow and may move the tool.
#[test]
fn a_modal_macro_call_moves_no_axis_and_leaves_no_position() {
    let fanuc = Dialect::fanuc_mill();
    assert_eq!(after("G66 P9100 X1. Z-5. R2.", &fanuc), "? ? ?");
    assert_eq!(after("G66 P9100 A1. B2.", &fanuc), "? ? ?");
    assert_eq!(after("G66 P9100 Z-5.\nG0 X1.", &fanuc), "1 ? ?");
    assert!(!last("G0 X5.\nG66 P9100 X1.", &fanuc).moves());
}

/// The dialects without a source for these codes keep them (D-5.1).
#[test]
fn the_other_dialects_keep_their_codes() {
    assert_eq!(after("G51 X0 Y0 P1", &Dialect::siemens_iso()), "0 0 7");
    assert_eq!(after("G68 X0 Y0 R0", &Dialect::siemens_iso()), "? ? 7");
    for (name, revision) in [
        ("fanuc-mill", 6),
        ("haas-mill", 6),
        ("fanuc-turn", 5),
        ("siemens-iso", 5),
        ("generic-iso", 6),
    ] {
        assert_eq!(Dialect::built_in_revision(name), Some(revision), "{name}");
    }
}

#[cfg(feature = "lint")]
mod lint {
    use super::mills;
    use nclex::dialect::Dialect;
    use nclex::lint::{Diagnostic, lint};
    use nclex::program::Program;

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

    /// The program of issue #92, and the line of its table that the profile
    /// knows.
    #[test]
    fn the_program_of_issue_92_has_no_finding() {
        for dialect in mills() {
            for line in ["G68 X0 Y0 R0", "G51 X0 Y0 P1", "G68 X0 Y0 R45."] {
                let body = format!("{line}\nG3 X0. Y5. I-5. J0. F1200.");
                assert_eq!(found(&body, &dialect), [""; 0], "{} {line}", dialect.name());
            }
        }
    }

    /// A wrong arc in a rotated system is still an error.
    #[test]
    fn a_wrong_arc_after_a_rotation_is_an_error() {
        for dialect in mills() {
            for line in ["G68 X0 Y0 R0", "G51 X0 Y0 P1", "G68 X0 Y0 R45."] {
                let body = format!("{line}\nG3 X0. Y9. I-5. J0. F1200.");
                assert_eq!(
                    found(&body, &dialect),
                    ["arc-radius-mismatch"],
                    "{} {line}",
                    dialect.name()
                );
            }
        }
    }

    /// A probing move in the mode in effect is no finding; beside another
    /// motion code, both take the axis words (N-7.2).
    #[test]
    fn a_probing_move_is_no_finding() {
        let haas = Dialect::haas_mill();
        assert_eq!(found("G31 Z1. F50.\nZ4.", &haas), [""; 0]);
        assert_eq!(found("G47 P0 (A) X1. Y1. J1. Z-1. F5.", &haas), [""; 0]);
        assert_eq!(found("G1 G31 Z1. F50.", &haas), ["axis-words-conflict"]);
    }

    #[test]
    fn a_known_additional_coordinate_system_is_no_finding() {
        assert_eq!(found("G54.1 P1\nG0 X1.", &Dialect::fanuc_mill()), [""; 0]);
        for line in ["G110", "G129", "G154 P1"] {
            let body = format!("{line}\nG0 X1.");
            assert_eq!(found(&body, &Dialect::haas_mill()), [""; 0], "{line}");
        }
    }
}
