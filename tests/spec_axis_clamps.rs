//! Axis clamps (0.7.1): the axis clamp group and the clamp axes of a code
//! (dialect specification, D-1.3, D-1.4, D-2.4, D-3.1, D-3.5, D-4 case 8,
//! D-5.1), the clamp of each axis in the state (state specification, M-2.1,
//! M-2.2, M-2.9), and the warning for a move of a clamped axis (lint
//! specification, N-7.6).

use nclex::dialect::{Code, Dialect, DialectErrorKind};
use nclex::modal::{Effect, Spindle};

/// A clamp code (`true`) or an unclamp code for `axes`.
fn clamp(on: bool, axes: &str) -> Code {
    Code::new()
        .with_effect(Effect::AxisClamp(on))
        .unwrap()
        .with_clamp_axes(axes.chars())
        .unwrap()
}

/// `fanuc-mill` with `M10` and `M11` clamping and unclamping `B`.
fn mill() -> Dialect {
    Dialect::fanuc_mill()
        .with_code('M', "10".parse().unwrap(), clamp(true, "B"))
        .unwrap()
        .with_code('M', "11".parse().unwrap(), clamp(false, "B"))
        .unwrap()
}

#[test]
fn d_1_4_the_axis_clamp_group() {
    let dialect = mill();
    assert!(dialect.effects('M', 10).contains(Effect::AxisClamp(true)));
    assert!(dialect.effects('M', 11).contains(Effect::AxisClamp(false)));
    // One effect of the group per code.
    let error = Code::new()
        .with_effect(Effect::AxisClamp(true))
        .unwrap()
        .with_effect(Effect::AxisClamp(false))
        .unwrap_err();
    assert_eq!(
        error.kind(),
        DialectErrorKind::ConflictingEffects(Effect::AxisClamp(true), Effect::AxisClamp(false))
    );
    // Beside effects of other groups.
    let both = clamp(true, "B")
        .with_effect(Effect::Spindle(Spindle::Stopped))
        .unwrap();
    let dialect = Dialect::fanuc_mill()
        .with_code('M', "10".parse().unwrap(), both)
        .unwrap();
    assert_eq!(dialect.effects('M', 10).len(), 2);
}

#[test]
fn d_1_3_clamp_axes_are_letters_in_the_order_of_axes() {
    let code = clamp(true, "cbX");
    assert_eq!(code.clamp_axes().collect::<String>(), "XBC");
    assert_eq!(Code::new().clamp_axes().count(), 0);
    assert_eq!(
        Code::new().with_clamp_axes(['B', '1']).unwrap_err().kind(),
        DialectErrorKind::InvalidAxis('1')
    );
    assert_eq!(
        Code::new().with_clamp_axes(['B', 'b']).unwrap_err().kind(),
        DialectErrorKind::RepeatedItem('B')
    );
    // No axes takes them away.
    let none = code.with_clamp_axes([]).unwrap();
    assert_eq!(none.clamp_axes().count(), 0);
    let dialect = mill();
    let entry = dialect.code('M', "10".parse().unwrap()).unwrap();
    assert_eq!(entry.clamp_axes().collect::<String>(), "B");
    assert_ne!(clamp(true, "B"), clamp(true, "C"));
}

#[test]
fn d_2_4_a_code_has_clamp_axes_exactly_when_it_clamps() {
    let m10 = "10".parse().unwrap();
    let error = Dialect::fanuc_mill()
        .with_code(
            'M',
            m10,
            Code::new().with_effect(Effect::AxisClamp(true)).unwrap(),
        )
        .unwrap_err();
    assert_eq!(error.kind(), DialectErrorKind::ClampWithoutAxes('M', m10));
    assert_eq!(
        error.to_string(),
        "M10 clamps or unclamps, so it needs clamp axes"
    );
    let error = Dialect::fanuc_mill()
        .with_code('M', m10, Code::new().with_clamp_axes(['B']).unwrap())
        .unwrap_err();
    assert_eq!(
        error.kind(),
        DialectErrorKind::ClampAxesWithoutClamp('M', m10)
    );
    assert_eq!(
        error.to_string(),
        "M10 has clamp axes but does not clamp or unclamp"
    );
    // Clamp axes are axes of the dialect.
    let error = Dialect::fanuc_mill()
        .with_code('M', m10, clamp(true, "BU"))
        .unwrap_err();
    assert_eq!(
        error.kind(),
        DialectErrorKind::ClampAxisNotAxis('M', m10, 'U')
    );
    assert_eq!(
        error.to_string(),
        "M10 clamps or unclamps 'U', which is not an axis of the dialect"
    );
    // An axis a code clamps stays an axis.
    let error = mill().with_axes("XYZAC".chars()).unwrap_err();
    assert_eq!(
        error.kind(),
        DialectErrorKind::ClampAxisNotAxis('M', m10, 'B')
    );
    assert!(mill().with_axes("XYZB".chars()).is_ok());
    // Taking the code away frees the axis.
    let freed = mill()
        .without_code('M', m10)
        .unwrap()
        .without_code('M', "11".parse().unwrap())
        .unwrap();
    assert!(freed.with_axes("XYZ".chars()).is_ok());
}

#[test]
fn d_5_1_no_built_in_dialect_clamps() {
    for name in Dialect::BUILT_IN {
        let dialect = Dialect::built_in(name).unwrap();
        for (address, code, entry) in dialect.codes() {
            let clamps = entry
                .effects()
                .iter()
                .any(|effect| matches!(effect, Effect::AxisClamp(_)));
            assert!(!clamps, "{name}: {address}{code}");
            assert_eq!(entry.clamp_axes().count(), 0, "{name}: {address}{code}");
        }
    }
    // Haas's brakes are known without effects.
    let haas = Dialect::haas_mill();
    for code in ["10", "11", "12", "13"] {
        let entry = haas.code('M', code.parse().unwrap()).unwrap();
        assert!(entry.effects().is_empty(), "M{code}");
    }
}

// D-3: clamp axes in files.

#[cfg(feature = "serde")]
mod files {
    use nclex::dialect::Dialect;
    use nclex::modal::Effect;

    fn load(text: &str) -> Result<Dialect, toml::de::Error> {
        toml::from_str(text)
    }

    /// A file based on `fanuc-mill` at the revision of 0.7, with `extra`.
    fn based(extra: &str) -> String {
        format!("format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 5\n{extra}")
    }

    #[test]
    fn d_3_1_clamp_axes_are_read_and_written() {
        let dialect = load(&based(
            "[add.M]\n\
             \"10\" = { effects = [\"axis-clamp\"], clamp_axes = [\"B\"], description = \"B-axis clamp\" }\n\
             \"11\" = { effects = [\"axis-unclamp\"], clamp_axes = [\"B\"] }\n",
        ))
        .unwrap();
        assert!(dialect.effects('M', 10).contains(Effect::AxisClamp(true)));
        assert!(dialect.effects('M', 11).contains(Effect::AxisClamp(false)));
        let entry = dialect.code('M', "10".parse().unwrap()).unwrap();
        assert_eq!(entry.clamp_axes().collect::<String>(), "B");
        assert_eq!(entry.description(), Some("B-axis clamp"));
        let written = toml::to_string(&dialect).unwrap();
        assert!(
            written.contains(
                "[codes.M.10]\neffects = [\"axis-clamp\"]\nclamp_axes = [\"B\"]\ndescription = \"B-axis clamp\"\n"
            ),
            "{written}"
        );
        assert_eq!(load(&written).unwrap(), dialect);
    }

    #[test]
    fn d_3_5_clamp_axes_are_written_in_the_order_of_axes() {
        let dialect = load(&based(
            "[add.M]\n\"10\" = { effects = [\"axis-clamp\"], clamp_axes = [\"C\", \"b\"] }\n",
        ))
        .unwrap();
        let written = toml::to_string(&dialect).unwrap();
        assert!(written.contains("clamp_axes = [\"B\", \"C\"]"), "{written}");
        // Other entries have no key.
        assert_eq!(written.matches("clamp_axes").count(), 1, "{written}");
    }

    #[test]
    fn d_4_clamp_axes_are_refused_when_they_do_not_fit() {
        for (entry, expected) in [
            (
                "{ effects = [\"axis-clamp\"] }",
                "add.M: M10: an effect of the axis clamp group needs `clamp_axes`",
            ),
            (
                "{ clamp_axes = [\"B\"] }",
                "add.M: M10: `clamp_axes` needs the effect \"axis-clamp\" or \"axis-unclamp\"",
            ),
            (
                "{ effects = [\"axis-clamp\"], clamp_axes = [] }",
                "add.M: M10: clamp_axes: give at least one axis",
            ),
            (
                "{ effects = [\"axis-clamp\"], clamp_axes = [\"B\", \"B\"] }",
                "add.M: M10: clamp_axes: 'B' is given twice",
            ),
            (
                "{ effects = [\"axis-clamp\"], clamp_axes = [\"1\"] }",
                "add.M: M10: clamp_axes: '1' cannot be an axis address",
            ),
            (
                "{ effects = [\"axis-clamp\"], clamp_axes = [\"B1\"] }",
                "clamp_axes must be one character, not \"B1\"",
            ),
            (
                "{ effects = [\"axis-clamp\"], clamp_axes = [\"U\"] }",
                "M10 clamps or unclamps 'U', which is not an axis of the dialect",
            ),
            (
                "{ effects = [\"axis-clamp\", \"axis-unclamp\"], clamp_axes = [\"B\"] }",
                "\"axis-clamp\" and \"axis-unclamp\" are effects of one group",
            ),
        ] {
            let text = based(&format!("[add.M]\n\"10\" = {entry}\n"));
            let error = load(&text).unwrap_err().to_string();
            assert!(error.contains(expected), "{entry}: {error}");
        }
        // A file that leaves out an axis a code clamps.
        let error = load(&based(
            "axes = [\"X\", \"Y\", \"Z\"]\n[add.M]\n\"10\" = { effects = [\"axis-clamp\"], clamp_axes = [\"B\"] }\n",
        ))
        .unwrap_err()
        .to_string();
        assert!(error.contains("'B', which is not an axis"), "{error}");
    }
}

// M-2: the clamp of each axis.

#[cfg(feature = "state")]
mod state {
    use super::{clamp, mill};
    use nclex::dialect::Dialect;
    use nclex::program::Program;
    use nclex::state::{State, StateIndex, states};
    use std::num::NonZeroUsize;

    fn clamps(text: &str, dialect: Dialect, axis: char) -> Vec<Option<bool>> {
        let program = Program::new(text, dialect).unwrap();
        states(&program)
            .map(|(_, state)| state.clamped(axis))
            .collect()
    }

    #[test]
    fn m_2_2_every_clamp_is_unknown_at_the_start() {
        let state = State::initial(&mill());
        for axis in "XYZABC".chars() {
            assert_eq!(state.clamped(axis), None, "{axis}");
        }
        assert_eq!(state.clamped('Q'), None);
        assert_eq!(state.clamped('1'), None);
    }

    #[test]
    fn m_2_9_clamp_codes_set_the_clamps_of_their_axes() {
        let text = "G0 B10.\nM10\nG0 X1.\nM11\nG0 B20.\n";
        assert_eq!(
            clamps(text, mill(), 'B'),
            [None, Some(true), Some(true), Some(false), Some(false)]
        );
        // Other axes keep theirs.
        assert_eq!(clamps(text, mill(), 'C'), [None; 5]);
        // The later of two codes for one axis decides.
        assert_eq!(clamps("M10 M11\n", mill(), 'B'), [Some(false)]);
        assert_eq!(clamps("M11 M10\n", mill(), 'B'), [Some(true)]);
        // One code for two axes.
        let both = Dialect::fanuc_mill()
            .with_code('M', "10".parse().unwrap(), clamp(true, "BC"))
            .unwrap();
        assert_eq!(clamps("M10\n", both.clone(), 'B'), [Some(true)]);
        assert_eq!(clamps("M10\n", both, 'C'), [Some(true)]);
    }

    #[test]
    fn m_2_9_a_call_makes_every_clamp_unknown() {
        // G65 calls a macro in fanuc-mill.
        assert_eq!(
            clamps("M10\nG65 P9810 B5.\nM10\n", mill(), 'B'),
            [Some(true), None, Some(true)]
        );
    }

    #[test]
    fn m_2_9_nothing_else_changes_a_clamp() {
        let text = "M10\nG28 B0\nT1 M6\nG92 B0\nG4 X1.\nM30\n(end)\n";
        assert_eq!(clamps(text, mill(), 'B'), [Some(true); 7]);
    }

    #[test]
    fn m_3_3_an_edit_of_a_clamp_reaches_every_later_line() {
        let text = format!("M10\n{}", "G1 X1. F100\n".repeat(20));
        let mut program = Program::new(text.as_str(), mill()).unwrap();
        let mut index = StateIndex::with_stride(NonZeroUsize::new(2).unwrap());
        index.state_at(&program, 20);
        let change = program.replace_lines(0..1, "M11\n").unwrap();
        index.update(&change);
        let fresh: Vec<_> = states(&program).map(|(_, state)| state).collect();
        for line in [20, 1, 10] {
            let state = index.state_at(&program, line).unwrap();
            assert_eq!(state.clamped('B'), Some(false), "line {line}");
            assert_eq!(Some(&state), fresh.get(line), "line {line}");
        }
    }
}

// N-7.6: a move of a clamped axis.

#[cfg(feature = "lint")]
mod lint {
    use super::{clamp, mill};
    use nclex::dialect::Dialect;
    use nclex::lint::{Category, ClampedAxisMoves, Lint, Rule, Severity};
    use nclex::program::Program;

    /// The line and message of each `clamped-axis-moves`.
    fn found(text: &str, dialect: Dialect) -> Vec<(usize, String)> {
        let program = Program::new(text, dialect).unwrap();
        Lint::empty()
            .with_rule(ClampedAxisMoves::default())
            .run(&program)
            .diagnostics()
            .iter()
            .map(|d| {
                assert_eq!(d.code(), "clamped-axis-moves");
                assert_eq!(d.severity(), Severity::Warning);
                (d.line().unwrap(), d.message().to_owned())
            })
            .collect()
    }

    fn moves(line: usize, axis: char) -> (usize, String) {
        (line, format!("{axis} moves while clamped; M11 unclamps it"))
    }

    #[test]
    fn n_7_6_a_move_of_a_clamped_axis_is_a_warning() {
        assert_eq!(ClampedAxisMoves::default().codes(), ["clamped-axis-moves"]);
        assert_eq!(ClampedAxisMoves::default().category(), Category::Modal);
        let text = "G0 B10.\nM10\nG0 B45.\nG1 X10. F100\nM11\nG0 B90.\n";
        assert_eq!(found(text, mill()), [moves(2, 'B')]);
        // A built-in rule: lint runs it by default.
        let program = Program::new(text, mill()).unwrap();
        let summary = Lint::new().run(&program);
        assert!(
            summary
                .diagnostics()
                .iter()
                .any(|d| d.code() == "clamped-axis-moves")
        );
    }

    #[test]
    fn n_7_6_a_move_is_a_change_of_position() {
        // B written again at its position moves nothing.
        assert_eq!(
            found("G0 B45.\nM10\nG1 X10. B45. F100\nG91 G0 B0\n", mill()),
            []
        );
        // Unknown at one end: from an unknown position, or to one.
        assert_eq!(found("M10\nG0 B45.\n", mill()), [moves(1, 'B')]);
        assert_eq!(found("G0 B45.\nM10\nG28 B0\n", mill()), [moves(2, 'B')]);
        // An incremental move.
        assert_eq!(found("G0 B45.\nM10\nG91 G0 B5.\n", mill()), [moves(2, 'B')]);
    }

    #[test]
    fn n_7_6_lines_that_are_not_judged() {
        // Unknown at the start: no clamp in the program.
        assert_eq!(found("G0 B10.\nG0 B45.\n", mill()), []);
        // A line that unclamps and moves, and one that clamps and moves.
        assert_eq!(found("G0 B10.\nM10\nM11 G0 B45.\n", mill()), []);
        assert_eq!(
            found("G0 B10.\nM10 G0 B45.\nG0 B50.\n", mill()),
            [moves(2, 'B')]
        );
        // Lines whose axis words move nothing along a path: a new position
        // (G92), a call, a line without a motion mode.
        assert_eq!(found("G0 B10.\nM10\nG92 B0\nG65 P9810 B5.\n", mill()), []);
        assert_eq!(found("M10\nG80 B5.\n", mill()), []);
        // A dialect without clamp codes.
        assert_eq!(found("G0 B10.\nM10\nG0 B45.\n", Dialect::fanuc_mill()), []);
    }

    #[test]
    fn n_7_6_one_warning_per_axis_in_the_order_of_axes() {
        let both = Dialect::fanuc_mill()
            .with_code('M', "10".parse().unwrap(), clamp(true, "CB"))
            .unwrap()
            .with_code('M', "11".parse().unwrap(), clamp(false, "BC"))
            .unwrap();
        assert_eq!(
            found("G0 B0 C0\nM10\nG0 C90. B45.\n", both),
            [moves(2, 'B'), moves(2, 'C')]
        );
    }

    #[test]
    fn n_7_6_the_first_code_that_unclamps_the_axis() {
        let codes = Dialect::fanuc_mill()
            .with_code('M', "10".parse().unwrap(), clamp(true, "BC"))
            .unwrap()
            .with_code('M', "13".parse().unwrap(), clamp(false, "C"))
            .unwrap()
            .with_code('M', "211".parse().unwrap(), clamp(false, "C"))
            .unwrap();
        assert_eq!(
            found("G0 B0 C0\nM10\nG0 B1. C1.\n", codes),
            [
                (2, "B moves while clamped (no code unclamps it)".to_owned()),
                (2, "C moves while clamped; M13 unclamps it".to_owned()),
            ]
        );
    }
}
