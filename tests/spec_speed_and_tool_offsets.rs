//! The speed group (dialect specification, D-1.4; state specification,
//! M-2.1, M-2.2, M-2.5), tool offset digits (D-1.8, D-3.1, D-4, M-2.5), the
//! codes the built-in dialects give the speed group (D-5.1), and how the
//! statistics, the queries and lint read them (T-2.2, T-2.3, T-3.4, S-3.1,
//! N-4.4).

use nclex::dialect::{Dialect, DialectErrorKind};
use nclex::modal::{Effect, SpeedMode};
use nclex::program::Program;
use nclex::query::tool_changes;
use nclex::stats::statistics;

/// `fanuc-turn` with `digits` tool offset digits.
fn lathe(digits: u8) -> Dialect {
    Dialect::fanuc_turn()
        .with_tool_offset_digits(digits)
        .unwrap()
}

#[test]
fn d_1_8_tool_offset_digits_are_1_to_3_or_none() {
    for name in Dialect::BUILT_IN {
        let dialect = Dialect::built_in(name).unwrap();
        assert_eq!(dialect.tool_offset_digits(), None, "{name}");
    }
    assert_eq!(Dialect::new("shop").unwrap().tool_offset_digits(), None);
    for digits in 1..=3 {
        assert_eq!(lathe(digits).tool_offset_digits(), Some(digits));
    }
    for digits in [0, 4, 255] {
        let error = Dialect::fanuc_turn()
            .with_tool_offset_digits(digits)
            .unwrap_err();
        assert_eq!(
            error.kind(),
            DialectErrorKind::InvalidToolOffsetDigits(digits)
        );
        assert_eq!(
            error.to_string(),
            format!("{digits} cannot be the tool offset digits; they are 1, 2 or 3")
        );
    }
    assert_ne!(lathe(2), Dialect::fanuc_turn());
    assert_eq!(
        lathe(2).with_tool_offset_digits(None).unwrap(),
        Dialect::fanuc_turn()
    );
}

#[test]
fn d_5_1_the_built_in_dialects_give_the_speed_group_to_their_sources_codes() {
    let surface = Effect::SpeedMode(SpeedMode::Surface);
    let rpm = Effect::SpeedMode(SpeedMode::Rpm);
    for (dialect, limit) in [
        (Dialect::fanuc_mill(), Some(92)),
        (Dialect::fanuc_turn(), Some(50)),
        (Dialect::generic_iso(), None),
    ] {
        let name = dialect.name();
        assert!(dialect.effects('G', 96).contains(surface), "{name}");
        assert!(dialect.effects('G', 97).contains(rpm), "{name}");
        let limits: Vec<_> = dialect
            .codes()
            .filter(|(_, _, entry)| entry.effects().contains(Effect::SpeedLimit))
            .map(|(address, code, _)| format!("{address}{code}"))
            .collect();
        assert_eq!(
            limits,
            limit
                .map(|code| format!("G{code}"))
                .into_iter()
                .collect::<Vec<_>>()
        );
        if let Some(code) = limit {
            // The coordinate system setting keeps its effect.
            assert!(dialect.effects('G', code).contains(Effect::SetPosition));
        }
    }
    for dialect in [Dialect::haas_mill(), Dialect::siemens_iso()] {
        let speed = dialect.codes().any(|(_, _, entry)| {
            entry
                .effects()
                .iter()
                .any(|effect| matches!(effect, Effect::SpeedMode(_) | Effect::SpeedLimit))
        });
        assert!(!speed, "{}", dialect.name());
    }
}

// D-3: the key `tool_offset_digits` and the names of the speed group.

#[cfg(feature = "serde")]
mod files {
    use super::lathe;
    use nclex::dialect::Dialect;
    use nclex::modal::{Effect, SpeedMode};

    fn load(text: &str) -> Result<Dialect, toml::de::Error> {
        toml::from_str(text)
    }

    /// A file based on `base` at its current revision, with `extra`.
    fn based(base: &str, extra: &str) -> String {
        let revision = Dialect::built_in_revision(base).unwrap();
        format!(
            "format = 2\nname = \"shop\"\nbase = \"{base}\"\nbase_revision = {revision}\n{extra}"
        )
    }

    #[test]
    fn d_3_1_tool_offset_digits_are_read_and_written_when_given() {
        let dialect = load(&based("fanuc-turn", "tool_offset_digits = 2\n")).unwrap();
        assert_eq!(dialect.tool_offset_digits(), Some(2));
        let text = toml::to_string(&dialect).unwrap();
        assert!(text.contains("\ntool_offset_digits = 2\n"), "{text}");
        assert_eq!(load(&text).unwrap(), dialect);
        let without = dialect.clone().with_tool_offset_digits(None).unwrap();
        let text = toml::to_string(&without).unwrap();
        assert!(!text.contains("tool_offset_digits"), "{text}");
        assert_eq!(load(&text).unwrap(), without);
        // A based file without the key keeps the base's none; a complete file
        // without it has none.
        let plain = load(&based("fanuc-turn", "")).unwrap();
        assert_eq!(plain.tool_offset_digits(), None);
        assert_eq!(plain.with_tool_offset_digits(2).unwrap(), dialect);
        assert_eq!(lathe(2).tool_offset_digits(), Some(2));
    }

    #[test]
    fn d_4_tool_offset_digits_are_an_integer_from_1_to_3() {
        for value in ["0", "4", "-1", "256", "\"2\"", "2.0", "[2]"] {
            let error = load(&based(
                "fanuc-turn",
                &format!("tool_offset_digits = {value}\n"),
            ))
            .unwrap_err()
            .to_string();
            assert!(
                error.contains("tool_offset_digits: must be an integer from 1 to 3"),
                "{value}: {error}"
            );
        }
    }

    #[test]
    fn d_1_4_the_speed_group_in_files() {
        let text = based(
            "siemens-iso",
            "[replace.G]\n\
             \"96\" = { effects = [\"speed-surface\"] }\n\
             \"97\" = { effects = [\"speed-rpm\"] }\n\
             \"50\" = { effects = [\"speed-limit\"] }\n",
        );
        let dialect = load(&text).unwrap();
        assert!(
            dialect
                .effects('G', 96)
                .contains(Effect::SpeedMode(SpeedMode::Surface))
        );
        assert!(
            dialect
                .effects('G', 97)
                .contains(Effect::SpeedMode(SpeedMode::Rpm))
        );
        assert!(dialect.effects('G', 50).contains(Effect::SpeedLimit));
        let written = toml::to_string(&dialect).unwrap();
        assert!(
            written.contains("[codes.G.50]\neffects = [\"speed-limit\"]\n"),
            "{written}"
        );
        assert_eq!(load(&written).unwrap(), dialect);
        // One effect of the group per code.
        let error = load(&based(
            "siemens-iso",
            "[replace.G]\n\"96\" = { effects = [\"speed-surface\", \"speed-limit\"] }\n",
        ))
        .unwrap_err()
        .to_string();
        assert!(error.contains("replace.G"), "{error}");
    }
}

// M-2: the speed mode, the speed limit and the tool word with offset digits.

#[cfg(feature = "state")]
mod state {
    use super::lathe;
    use nclex::dialect::Dialect;
    use nclex::modal::SpeedMode;
    use nclex::program::Program;
    use nclex::state::{State, states};

    fn walk(text: &str, dialect: Dialect) -> Vec<State> {
        let program = Program::new(text, dialect).unwrap();
        states(&program).map(|(_, state)| state).collect()
    }

    fn texts(values: impl Iterator<Item = Option<nclex::number::Decimal>>) -> Vec<Option<String>> {
        values.map(|value| value.map(|v| v.to_string())).collect()
    }

    fn some(values: &[&str]) -> Vec<Option<String>> {
        values
            .iter()
            .map(|&v| (!v.is_empty()).then(|| v.to_owned()))
            .collect()
    }

    #[test]
    fn m_2_2_a_program_starts_in_revolutions_per_minute() {
        for name in Dialect::BUILT_IN {
            let state = State::initial(&Dialect::built_in(name).unwrap());
            assert_eq!(state.speed_mode(), SpeedMode::Rpm, "{name}");
            assert_eq!(state.speed_limit(), None, "{name}");
        }
    }

    #[test]
    fn m_2_5_the_speed_mode_says_what_the_speed_word_is() {
        let states = walk(
            "G50 S2500\nG96 S180 M3\nG1 X20. F0.2\nG97 S1200\nG96\nS150\nG97\nG97\n",
            Dialect::fanuc_turn(),
        );
        let modes: Vec<_> = states.iter().map(State::speed_mode).collect();
        let (rpm, surface) = (SpeedMode::Rpm, SpeedMode::Surface);
        assert_eq!(
            modes,
            [rpm, surface, surface, rpm, surface, surface, rpm, rpm]
        );
        // A change of mode without a speed leaves the speed unknown; a code
        // of the mode in effect keeps it.
        assert_eq!(
            texts(states.iter().map(State::speed)),
            some(&["", "180", "180", "1200", "", "150", "", ""])
        );
        assert_eq!(
            texts(states.iter().map(State::speed_limit)),
            some(&["2500"; 8])
        );
        let states = walk("S1000 M3\nG97\nG97 S#1\n", Dialect::fanuc_turn());
        assert_eq!(
            texts(states.iter().map(State::speed)),
            some(&["1000", "1000", ""])
        );
    }

    #[test]
    fn m_2_5_a_speed_word_after_the_line_s_codes() {
        // The speed word is read after the codes of its line, wherever it is.
        let states = walk("S2000 G50\nS180 G96\n", Dialect::fanuc_turn());
        assert_eq!(
            texts(states.iter().map(State::speed_limit)),
            some(&["2000", "2000"])
        );
        assert_eq!(texts(states.iter().map(State::speed)), some(&["", "180"]));
        // A value that is not a number makes the one the word is for unknown,
        // and leaves the other.
        let states = walk(
            "S500 M3\nG50 S3000\nG50 S#1\nG50 S2000\nS#2\nG50 S12345678901234567890\nS600\nG96 S#2\n",
            Dialect::fanuc_turn(),
        );
        assert_eq!(
            texts(states.iter().map(State::speed_limit)),
            some(&["", "3000", "", "2000", "2000", "", "", ""])
        );
        assert_eq!(
            texts(states.iter().map(State::speed)),
            some(&["500", "500", "500", "500", "", "", "600", ""])
        );
        // A change of mode on a line whose speed word is a limit: the speed
        // is not stated.
        for (limit, known) in [("3000", "3000"), ("#1", "")] {
            let source = format!("S500 M3\nG96 G50 S{limit}\n");
            let states = walk(&source, Dialect::fanuc_turn());
            assert_eq!(texts(states.iter().map(State::speed)), some(&["500", ""]));
            assert_eq!(
                texts(states.iter().map(State::speed_limit)),
                some(&["", known])
            );
        }
    }

    #[test]
    fn m_2_5_a_speed_limit_on_a_machining_centre() {
        let states = walk("G92 S4000\nG92 X0 Y0\nS1200 M3\n", Dialect::fanuc_mill());
        assert_eq!(
            texts(states.iter().map(State::speed_limit)),
            some(&["4000"; 3])
        );
        assert_eq!(
            texts(states.iter().map(State::speed)),
            some(&["", "", "1200"])
        );
    }

    fn tools(states: &[State]) -> Vec<(Option<i64>, Option<i64>, Option<i64>)> {
        states
            .iter()
            .map(|s| (s.tool(), s.radius_offset(), s.length_offset()))
            .collect()
    }

    #[test]
    fn m_2_5_tool_offset_digits_split_the_tool_word() {
        let states = walk("T0303\nT0304\nT12\nT0\nT1.5\nT#1\nT-101\nT0505\n", lathe(2));
        assert_eq!(
            tools(&states),
            [
                (Some(3), Some(3), Some(3)),
                (Some(3), Some(4), Some(4)),
                (Some(0), Some(12), Some(12)),
                (Some(0), Some(0), Some(0)),
                (None, None, None),
                (None, None, None),
                (None, None, None),
                (Some(5), Some(5), Some(5)),
            ]
        );
        let states = walk("T12345\nT7\n", lathe(3));
        assert_eq!(
            tools(&states),
            [
                (Some(12), Some(345), Some(345)),
                (Some(0), Some(7), Some(7))
            ]
        );
        let states = walk("T0303\n", lathe(1));
        assert_eq!(tools(&states), [(Some(30), Some(3), Some(3))]);
        // Without them the whole value is the tool.
        let states = walk("T0303\n", Dialect::fanuc_turn());
        assert_eq!(tools(&states), [(Some(303), None, None)]);
        // Offset words, where the dialect has them, set their offset after.
        let mill = Dialect::fanuc_mill().with_tool_offset_digits(2).unwrap();
        let states = walk("T1203 D7\nH9 T1204\n", mill);
        assert_eq!(
            tools(&states),
            [(Some(12), Some(7), Some(3)), (Some(12), Some(4), Some(4))]
        );
    }
}

#[test]
fn t_2_2_tools_without_their_offset_digits() {
    let program = Program::new("T0101\nT0102\nT0303\nT-1\nT1.5\nT0100\n", lathe(2)).unwrap();
    let stats = statistics(program.lines());
    assert_eq!(stats.tools(), [1, 3]);
    assert_eq!(stats.tools_left_out(), 2);
    let program = Program::new("T0101\nT0102\n", Dialect::fanuc_turn()).unwrap();
    assert_eq!(statistics(program.lines()).tools(), [101, 102]);
}

#[test]
fn t_2_3_a_speed_limit_is_not_a_speed() {
    let program = Program::new(
        "G50 S3000\nG96 S180 M3\nG97 S1200\nG50 S#1\nS5000 G50\n",
        Dialect::fanuc_turn(),
    )
    .unwrap();
    let stats = statistics(program.lines());
    let speeds = stats.speeds().unwrap();
    assert_eq!(
        (speeds.start().to_string(), speeds.end().to_string()),
        ("180".to_owned(), "1200".to_owned())
    );
    assert_eq!(stats.speeds_left_out(), 0);
    // Without the effect, G50 S3000 is a speed.
    let dialect = Dialect::siemens_iso();
    let program = Program::new("G50 S3000\nS180\n", dialect).unwrap();
    let speeds = statistics(program.lines()).speeds().unwrap();
    assert_eq!(speeds.end().to_string(), "3000");
}

#[cfg(feature = "state")]
#[test]
fn t_3_4_motion_lines_by_speed_mode() {
    use nclex::stats::motion_statistics;

    let text = "G97 S1000 M3\nG0 X60. Z2.\nG1 X50. Z0 F0.2\nG96 S180\nG1 X20.\nX10.\nG81 Z-5. R1.\nG0 X60.\n";
    let stats = motion_statistics(&Program::new(text, Dialect::fanuc_turn()).unwrap(), 3);
    let modes = [SpeedMode::Rpm, SpeedMode::Surface].map(|mode| stats.speed_moves_in(mode));
    // Rapid lines are counted in neither, as for the feed modes.
    assert_eq!(modes, [1, 3]);
}

#[test]
fn s_3_1_a_tool_change_is_a_change_of_tool_not_of_offset() {
    let program = Program::new("T0101\nT0102\nT0202\nT0101\nT#1\nT#1\n", lathe(2)).unwrap();
    let changes: Vec<_> = tool_changes(program.lines(), 'T')
        .map(|change| (change.line().index(), change.tool()))
        .collect();
    assert_eq!(
        changes,
        [
            (0, Some(1)),
            (2, Some(2)),
            (3, Some(1)),
            (4, None),
            (5, None)
        ]
    );
    let program = Program::new("T0101\nT0102\n", Dialect::fanuc_turn()).unwrap();
    assert_eq!(tool_changes(program.lines(), 'T').count(), 2);
}

#[cfg(feature = "lint")]
#[test]
fn n_4_4_a_speed_limit_needs_no_spindle() {
    use nclex::lint::{Lint, SpeedWithoutSpindle};

    let lines = |text: &str, dialect: Dialect| -> Vec<usize> {
        let program = Program::new(text, dialect).unwrap();
        Lint::empty()
            .with_rule(SpeedWithoutSpindle::default())
            .run(&program)
            .diagnostics()
            .iter()
            .filter_map(nclex::lint::Diagnostic::line)
            .collect()
    };
    assert_eq!(
        lines("G50 S3000\nG96 S180\nM3\n", Dialect::fanuc_turn()),
        [1]
    );
    assert_eq!(lines("G92 S4000\nS1200\n", Dialect::fanuc_mill()), [1]);
    assert_eq!(lines("G50 S3000\n", Dialect::siemens_iso()), [0]);
}
