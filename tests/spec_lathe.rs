//! Lathes in FANUC's G code system A: incremental addresses (dialect
//! specification, D-1.7, D-2.1, D-3), the default feed mode (D-1.1, M-2.2),
//! the axis words they read (L-6.3, M-2.5 to M-2.7, M-4, N-7.2), word roles
//! without an address (M-1.2, N-4) and the revision 5 of `fanuc-turn`
//! (D-5.1).

#![cfg(any(feature = "serde", feature = "sim"))]

use nclex::dialect::Dialect;

#[cfg(feature = "sim")]
fn dec(text: &str) -> nclex::number::Decimal {
    text.parse().unwrap()
}

/// A lathe with `X Z C`, `U` and `W` for `X` and `Z`, and the codes of
/// `generic-iso`: `G90` and `G91` are the distance modes there.
fn lathe() -> Dialect {
    Dialect::new("lathe")
        .unwrap()
        .with_axes(['X', 'Z', 'C'])
        .and_then(|d| d.with_incremental_addresses([('X', 'U'), ('Z', 'W')]))
        .unwrap()
}

// D-3: the keys `default_feed_mode` and `incremental_addresses`.

#[cfg(feature = "serde")]
mod files {
    use super::lathe;
    use nclex::dialect::Dialect;
    use nclex::modal::FeedMode;

    fn load(text: &str) -> Result<Dialect, toml::de::Error> {
        toml::from_str(text)
    }

    fn pairs(dialect: &Dialect) -> Vec<(char, char)> {
        dialect.incremental_addresses().collect()
    }

    /// A complete file with no codes, and `extra` after `complete_codes`.
    fn complete(extra: &str) -> String {
        format!(
            r#"format = 2
name = "shop"
comment = [";", "()"]
program_delimiters = ["%"]
block_skip = "/"
block_number = "N"
axes = ["X", "Z", "C"]
arc_centres = "incremental"
arc_tolerance_mm = "0.002"
arc_tolerance_inch = "0.0002"
radius_tolerance_mm = "0.003"
radius_tolerance_inch = "0.0003"
default_units = "mm"
default_plane = "zx"
complete_codes = []
{extra}

[words]
tool = "T"
radius_offset = "D"
length_offset = "H"
feed = "F"
speed = "S"

[codes]
G = {{}}
M = {{}}
"#
        )
    }

    /// A file based on `base` at its current revision, with `extra`.
    fn based(base: &str, extra: &str) -> String {
        format!(
            "format = 2\nname = \"shop\"\nbase = \"{base}\"\nbase_revision = {}\n{extra}\n",
            Dialect::built_in_revision(base).unwrap()
        )
    }

    #[test]
    fn a_complete_file_may_leave_both_keys_out() {
        let dialect = load(&complete("")).unwrap();
        assert_eq!(dialect.default_feed_mode(), FeedMode::PerMinute);
        assert_eq!(pairs(&dialect), []);
        let text = complete(
            "default_feed_mode = \"per-revolution\"\n\
             incremental_addresses = { Z = \"w\", X = \"U\" }",
        );
        let dialect = load(&text).unwrap();
        assert_eq!(dialect.default_feed_mode(), FeedMode::PerRevolution);
        assert_eq!(pairs(&dialect), [('X', 'U'), ('Z', 'W')]);
        let text = complete("default_feed_mode = \"per-minute\"\nincremental_addresses = {}");
        let dialect = load(&text).unwrap();
        assert_eq!(dialect.default_feed_mode(), FeedMode::PerMinute);
        assert_eq!(pairs(&dialect), []);
    }

    #[test]
    fn a_based_file_keeps_or_replaces_each_key_whole() {
        let kept = load(&based("fanuc-turn", "")).unwrap();
        assert_eq!(kept.default_feed_mode(), FeedMode::PerRevolution);
        assert_eq!(
            pairs(&kept),
            [('X', 'U'), ('Y', 'V'), ('Z', 'W'), ('C', 'H')]
        );
        let text = based(
            "fanuc-turn",
            "default_feed_mode = \"per-minute\"\nincremental_addresses = { X = \"U\" }",
        );
        let replaced = load(&text).unwrap();
        assert_eq!(replaced.default_feed_mode(), FeedMode::PerMinute);
        assert_eq!(pairs(&replaced), [('X', 'U')]);
        // Axes without `Y` leave `V` without its axis: the file gives the
        // incremental addresses too.
        let message = load(&based("fanuc-turn", "axes = [\"X\", \"Z\"]"))
            .unwrap_err()
            .to_string();
        assert!(message.contains("incremental_addresses"), "{message}");
        assert!(message.contains("'Y' is not an axis"), "{message}");
        let text = based(
            "fanuc-turn",
            "axes = [\"X\", \"Z\"]\nincremental_addresses = { X = \"U\", Z = \"W\" }",
        );
        assert_eq!(pairs(&load(&text).unwrap()), [('X', 'U'), ('Z', 'W')]);
        // A mill may have them too.
        let text = based("fanuc-mill", "incremental_addresses = { X = \"U\" }");
        assert_eq!(pairs(&load(&text).unwrap()), [('X', 'U')]);
    }

    #[test]
    fn the_keys_take_letters_and_two_feed_modes() {
        for value in [
            r#"{ X = "UU" }"#,
            r#"{ XX = "U" }"#,
            r#"{ X = "" }"#,
            r#"{ X = "1" }"#,
            r#"{ Y = "V" }"#,
            r#"{ X = "Z" }"#,
            r#"{ X = "F" }"#,
            r#"{ X = "U", Z = "U" }"#,
            r#""U""#,
        ] {
            let text = complete(&format!("incremental_addresses = {value}"));
            let message = load(&text).unwrap_err().to_string();
            assert!(
                message.contains("incremental_addresses"),
                "{value}: {message}"
            );
        }
        for value in [r#""per-second""#, r#""inverse-time""#, "1"] {
            let text = complete(&format!("default_feed_mode = {value}"));
            let message = load(&text).unwrap_err().to_string();
            assert!(message.contains("default_feed_mode"), "{value}: {message}");
        }
    }

    #[test]
    fn the_files_of_nctab_and_of_0_3_have_neither() {
        let dialect = load("id = \"old-shop\"\naxes = [\"X\", \"Z\", \"U\", \"W\"]\n").unwrap();
        assert_eq!(dialect.default_feed_mode(), FeedMode::PerMinute);
        assert_eq!(pairs(&dialect), []);
        assert!(dialect.is_axis('U'));
        for key in [
            "default_feed_mode = \"per-revolution\"",
            "incremental_addresses = { X = \"U\" }",
        ] {
            let message = load(&format!("id = \"old-shop\"\n{key}\n"))
                .unwrap_err()
                .to_string();
            assert!(
                message.contains("is a key of dialect files of format 2"),
                "{key}: {message}"
            );
        }
    }

    #[test]
    fn the_keys_are_written_only_when_they_differ_from_a_file_of_0_4() {
        let text = toml::to_string(&Dialect::fanuc_mill()).unwrap();
        assert!(!text.contains("default_feed_mode"), "{text}");
        assert!(!text.contains("incremental_addresses"), "{text}");
        let shop = load(&based("fanuc-turn", "")).unwrap();
        let text = toml::to_string(&shop).unwrap();
        let at = |key: &str| text.find(key).unwrap_or_else(|| panic!("{key}\n{text}"));
        assert!(
            text.contains("\ndefault_feed_mode = \"per-revolution\"\n"),
            "{text}"
        );
        // After the complete tables, the feed mode before the incremental
        // addresses, whose axes come in the order of the axes; then the words.
        assert!(at("complete_codes") < at("default_feed_mode"));
        assert!(at("default_feed_mode") < at("incremental_addresses"));
        assert!(at("X = \"U\"") < at("Y = \"V\""));
        assert!(at("Y = \"V\"") < at("Z = \"W\""));
        assert!(at("Z = \"W\"") < at("[words]"));
        assert_eq!(load(&text).unwrap(), shop);
        let json = serde_json::to_string(&lathe()).unwrap();
        assert!(
            json.contains(r#""incremental_addresses":{"X":"U","Z":"W"}"#),
            "{json}"
        );
        assert!(!json.contains("default_feed_mode"), "{json}");
    }
}

// L-6.3, M-2.2, M-2.5 to M-2.7: the state.

#[cfg(feature = "sim")]
mod state {
    use super::{dec, lathe};
    use nclex::dialect::Dialect;
    use nclex::lex::LineKind;
    use nclex::modal::{FeedMode, Motion};
    use nclex::program::Program;
    use nclex::state::{State, states};

    fn walk(text: &str, dialect: Dialect) -> Vec<State> {
        let program = Program::new(text, dialect).unwrap();
        states(&program).map(|(_, state)| state).collect()
    }

    /// The positions of `X` and `Z` after each line, as text.
    fn xz(states: &[State]) -> Vec<(Option<String>, Option<String>)> {
        states
            .iter()
            .map(|state| {
                let at = |axis| state.position(axis).map(|value| value.to_string());
                (at('X'), at('Z'))
            })
            .collect()
    }

    fn at(x: Option<&str>, z: Option<&str>) -> (Option<String>, Option<String>) {
        (x.map(String::from), z.map(String::from))
    }

    #[test]
    fn l_6_3_a_word_of_an_incremental_address_makes_a_motion_line() {
        let kinds = |dialect: Dialect| -> Vec<LineKind> {
            let program = Program::new("U1.\nW-2.\nV3\n", dialect).unwrap();
            program.lines().map(|line| line.facts().kind()).collect()
        };
        assert_eq!(kinds(Dialect::fanuc_turn()), [LineKind::Motion; 3]);
        let mill = kinds(Dialect::fanuc_mill());
        assert!(
            mill.iter().all(|&kind| kind != LineKind::Motion),
            "{mill:?}"
        );
    }

    #[test]
    fn m_2_2_the_feed_mode_starts_as_the_dialect_has_it() {
        let modes = |dialect: Dialect, text: &str| -> Vec<FeedMode> {
            walk(text, dialect).iter().map(State::feed_mode).collect()
        };
        assert_eq!(
            modes(Dialect::fanuc_turn(), "G0 X10.\nG98\nG99\n"),
            [
                FeedMode::PerRevolution,
                FeedMode::PerMinute,
                FeedMode::PerRevolution
            ]
        );
        assert_eq!(
            modes(Dialect::fanuc_mill(), "G0 X10.\nG95\n"),
            [FeedMode::PerMinute, FeedMode::PerRevolution]
        );
        let lathe = lathe().with_default_feed_mode(FeedMode::PerRevolution);
        assert_eq!(modes(lathe, "G94\n"), [FeedMode::PerMinute]);
        assert_eq!(
            State::initial(&Dialect::fanuc_turn()).feed_mode(),
            FeedMode::PerRevolution
        );
    }

    #[test]
    fn m_2_6_a_word_of_an_incremental_address_moves_its_axis_by_its_value() {
        let text = "U1.\nG0 X50. Z2.\nU-10.\nG91 X1. U1.\nW-1.5\nG90 X20. W#1\n";
        assert_eq!(
            xz(&walk(text, lathe())),
            [
                // From an unknown position, an unknown one.
                at(None, None),
                at(Some("50"), Some("2")),
                // In absolute mode too, and in incremental mode alike.
                at(Some("40"), Some("2")),
                at(Some("42"), Some("2")),
                at(Some("42"), Some("0.5")),
                // An expression makes the axis unknown.
                at(Some("20"), None),
            ]
        );
    }

    #[test]
    fn m_2_6_the_effects_of_the_axis_words_group_apply_to_incremental_addresses() {
        let text = "G0 X10. Z5.\nG4 U1.5\nG50 U2.\nG50 X0 W1.\nG28 U0\nG1 W-2.\n";
        let states = walk(text, Dialect::fanuc_turn());
        assert_eq!(
            xz(&states),
            [
                at(Some("10"), Some("5")),
                // A dwell: no move.
                at(Some("10"), Some("5")),
                // A coordinate system setting: the position plus the value.
                at(Some("12"), Some("5")),
                at(Some("0"), Some("6")),
                // A reference return: the axis is unknown.
                at(None, Some("6")),
                at(None, Some("4")),
            ]
        );
        let moves: Vec<bool> = states.iter().map(State::moves).collect();
        assert_eq!(moves, [true, false, false, false, true, true]);
    }

    #[test]
    fn m_1_2_a_fanuc_lathe_has_no_offset_words_and_h_moves_c() {
        let states = walk("G0 C10. T0303\nH90. D5\n", Dialect::fanuc_turn());
        let c: Vec<_> = states.iter().map(|state| state.position('C')).collect();
        assert_eq!(c, [Some(dec("10")), Some(dec("100"))]);
        // The `T` word gives the offset number; `D` and `H` give none.
        for state in &states {
            assert_eq!(state.tool(), Some(303));
            assert_eq!((state.radius_offset(), state.length_offset()), (None, None));
        }
    }

    #[test]
    fn m_2_5_every_line_of_a_turning_cycle_leaves_the_positions() {
        let text = "G0 X52. Z2.\nG90 X48. Z-30. F0.2\nX46.\nU-8. W-32.\nG0 X100.\n";
        let states = walk(text, Dialect::fanuc_turn());
        assert_eq!(
            xz(&states),
            [
                at(Some("52"), Some("2")),
                at(Some("52"), Some("2")),
                at(Some("52"), Some("2")),
                at(Some("52"), Some("2")),
                at(Some("100"), Some("2")),
            ]
        );
        let motions: Vec<_> = states.iter().map(State::motion).collect();
        let cycle = Some(Motion::Cycle(90));
        assert_eq!(
            motions,
            [
                Some(Motion::Rapid),
                cycle,
                cycle,
                cycle,
                Some(Motion::Rapid)
            ]
        );
        let moves: Vec<bool> = states.iter().map(State::moves).collect();
        assert_eq!(moves, [true, false, false, false, true]);
    }

    #[test]
    fn m_2_6_the_multiple_repetitive_cycles() {
        // `G70` ends at the start point; after `G71` to `G76` the positions
        // are unknown (D-5.1).
        let text =
            "G0 X52. Z2.\nG70 P10 Q20\nG71 U2. R0.5\nG0 X52. Z2.\nG74 X20. Z-10. P1 Q1 F0.1\n";
        assert_eq!(
            xz(&walk(text, Dialect::fanuc_turn())),
            [
                at(Some("52"), Some("2")),
                at(Some("52"), Some("2")),
                at(None, None),
                at(Some("52"), Some("2")),
                at(None, None),
            ]
        );
    }

    #[test]
    fn m_2_5_a_mill_cycle_moves_as_before() {
        let text = "G0 X0 Y0 Z10.\nG81 X1. Y1. Z-5. R1.\nX2.\n";
        let states = walk(text, Dialect::fanuc_mill());
        let x: Vec<_> = states.iter().map(|state| state.position('X')).collect();
        assert_eq!(x, [Some(dec("0")), Some(dec("1")), Some(dec("2"))]);
    }
}

// M-4: path lengths.

#[cfg(feature = "sim")]
#[test]
fn m_4_2_an_incremental_address_moves_its_axis_in_the_path() {
    use nclex::path::{Measure, Reason, segments};
    use nclex::program::Program;

    let text = "G0 X50. Z2.\nG1 U-10. F0.2\nW-30.\nG90 X40. Z-20.\nG0 X100.\n";
    let program = Program::new(text, Dialect::fanuc_turn()).unwrap();
    let measures: Vec<_> = segments(&program, 3)
        .map(|(line, measure)| (line.index(), measure))
        .collect();
    assert_eq!(
        measures,
        [
            (0, Measure::Unmeasured(Reason::Position)),
            (1, Measure::Linear(dec("10"))),
            (2, Measure::Linear(dec("30"))),
            // The cycle line is not a motion line; the rapid starts where
            // the cycle started.
            (4, Measure::Rapid(dec("60"))),
        ]
    );
}

// N-7.2: the axis words of an incremental address.

#[cfg(feature = "lint")]
#[test]
fn n_7_2_a_word_of_an_incremental_address_is_an_axis_word() {
    use nclex::lint::{AxisWordsConflict, Lint};
    use nclex::program::Program;

    let found = |source: &str| -> Vec<String> {
        let program = Program::new(source, Dialect::fanuc_turn()).unwrap();
        Lint::empty()
            .with_rule(AxisWordsConflict::default())
            .run(&program)
            .diagnostics()
            .iter()
            .map(|d| d.message().to_owned())
            .collect()
    };
    assert_eq!(
        found("G1 G28 U0\n"),
        ["G1 and G28 both take the axis words"]
    );
    assert_eq!(
        found("G1 G90 W-2.\n"),
        ["G1 and G90 both take the axis words"]
    );
    assert_eq!(found("G28 U0 W0\n"), Vec::<String>::new());
    assert_eq!(found("G1 G28 P1\n"), Vec::<String>::new());
}

#[cfg(feature = "lint")]
#[test]
fn n_4_a_rule_about_a_role_without_an_address_is_done() {
    use nclex::dialect::WordRole;
    use nclex::lint::{
        CompWithoutOffset, FeedMissing, LengthCompWithoutOffset, Lint, SpeedWithoutSpindle,
        ToolNotChanged,
    };
    use nclex::program::Program;

    let codes = |source: &str, dialect: Dialect| -> Vec<String> {
        let program = Program::new(source, dialect).unwrap();
        let mut codes: Vec<_> = Lint::empty()
            .with_rule(CompWithoutOffset::default())
            .with_rule(LengthCompWithoutOffset::default())
            .with_rule(SpeedWithoutSpindle::default())
            .with_rule(FeedMissing::default())
            .with_rule(ToolNotChanged::default())
            .run(&program)
            .diagnostics()
            .iter()
            .map(|d| d.code().to_owned())
            .collect();
        codes.sort_unstable();
        codes
    };
    let program = "T1\nS100\nG1 X1.\nG41 X2.\nG43 Z1.\nM30\n";
    assert_eq!(
        codes(program, Dialect::fanuc_mill()),
        [
            "comp-without-offset",
            "feed-missing",
            "length-comp-without-offset",
            "speed-without-spindle",
            "tool-not-changed",
        ]
    );
    let mut bare = Dialect::fanuc_mill();
    for &role in WordRole::ALL {
        bare = bare.with_address(role, None).unwrap();
    }
    assert_eq!(codes(program, bare), Vec::<String>::new());
    // A Fanuc lathe's G41 takes its offset from the `T` word.
    assert_eq!(
        codes(
            "T0101 M3 S500\nG41 G1 X10. Z0 F0.2\n",
            Dialect::fanuc_turn()
        ),
        Vec::<String>::new()
    );
}
