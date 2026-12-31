//! Codes with a fraction (`G50.1`) and above 65535 have effects as any other
//! code (D-1.3): every part of nclex that reads effects reads theirs.

use nclex::dialect::{Code, Dialect, DialectErrorKind};
use nclex::lex::LineKind;
use nclex::modal::{Effect, Motion, Spindle};
use nclex::number::Decimal;
use nclex::program::Program;

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// `fanuc-mill` with one more code, or another entry for one it has.
fn with(code: &str, effects: &[Effect]) -> Dialect {
    also(Dialect::fanuc_mill(), code, effects)
}

fn also(dialect: Dialect, code: &str, effects: &[Effect]) -> Dialect {
    let entry = effects.iter().fold(Code::new(), |entry, &effect| {
        entry.with_effect(effect).unwrap()
    });
    let (address, code) = code.split_at(1);
    dialect
        .with_code(address.chars().next().unwrap(), dec(code), entry)
        .unwrap()
}

#[test]
fn any_code_has_any_effect_but_cycle() {
    for code in ["G50.1", "G65536", "M19.5"] {
        let dialect = with(code, &[Effect::NoMove, Effect::Spindle(Spindle::Stopped)]);
        let (address, value) = code.split_at(1);
        let address = address.chars().next().unwrap();
        let entry = dialect.code(address, dec(value)).unwrap();
        assert!(entry.effects().contains(Effect::NoMove), "{code}");
        assert_eq!(entry.effects().len(), 2, "{code}");
    }
    // The state keeps a cycle by its number, an integer that fits in 16 bits.
    for code in ["73.7", "65536"] {
        let cycle = Code::new()
            .with_effect(Effect::Motion(Motion::Cycle(73)))
            .unwrap();
        let error = Dialect::fanuc_mill()
            .with_code('G', dec(code), cycle)
            .unwrap_err();
        assert_eq!(error.kind(), DialectErrorKind::EffectOnCode('G', dec(code)));
        assert_eq!(
            error.to_string(),
            format!("G{code} cannot be a canned cycle: only an integer code from 0 to 65535 can")
        );
    }
}

#[test]
fn a_code_with_a_fraction_is_not_its_whole_number() {
    let dialect = with("G50.1", &[Effect::NoMove]);
    assert!(dialect.effects('G', 50).is_empty());
    let dialect = with("G4.1", &[Effect::Call]);
    assert!(dialect.effects('G', 4).contains(Effect::NoMove));
    assert!(!dialect.effects('G', 4).contains(Effect::Call));
}

/// The kind of a line is what its codes do in the dialect (L-6.3).
#[test]
fn a_motion_code_with_a_fraction_makes_a_motion_line() {
    let dialect = with("G2.4", &[Effect::Motion(Motion::ArcClockwise)]);
    for (line, kind) in [
        ("G2.4", LineKind::Motion),
        ("g02.40", LineKind::Motion),
        ("G2.5", LineKind::Prep),
        ("G50.1", LineKind::Prep),
    ] {
        let program = Program::new(line, dialect.clone()).unwrap();
        assert_eq!(program.line(0).unwrap().facts().kind(), kind, "{line}");
    }
}

#[cfg(feature = "state")]
mod state {
    use super::{also, dec, with};
    use nclex::dialect::{Code, Dialect};
    use nclex::modal::{Effect, FeedMode, Motion, Spindle};
    use nclex::program::Program;
    use nclex::query::{motion_mode_lines, tool_loads};
    use nclex::state::{State, states};
    use nclex::stats::statistics;

    fn last(text: &str, dialect: &Dialect) -> State {
        let program = Program::new(text, dialect.clone()).unwrap();
        states(&program).last().unwrap().1
    }

    #[test]
    fn the_state_takes_every_effect_of_such_a_code() {
        let dialect = with(
            "G93.1",
            &[
                Effect::FeedMode(FeedMode::PerRevolution),
                Effect::Motion(Motion::Linear),
            ],
        );
        let dialect = also(dialect, "M19.5", &[Effect::Spindle(Spindle::Clockwise)]);
        for text in ["G93.1 M19.5", "g093.10 m019.50", "G93.1\nM19.5"] {
            let state = last(text, &dialect);
            assert_eq!(state.feed_mode(), FeedMode::PerRevolution, "{text}");
            assert_eq!(state.motion(), Some(Motion::Linear), "{text}");
            assert_eq!(state.spindle(), Spindle::Clockwise, "{text}");
        }
        // The whole codes beside them have none of it.
        let state = last("G93 M19", &dialect);
        assert_eq!(state.feed_mode(), FeedMode::PerMinute);
        assert_eq!(state.motion(), None);
    }

    #[test]
    fn its_axis_words_are_what_its_effect_says() {
        let text = "G0 X5. Y6.\nG51.1 X0. Y0.";
        for (effect, x, y) in [
            (Effect::NoMove, Some("5"), Some("6")),
            (Effect::SetPosition, Some("0"), Some("0")),
            (Effect::ReferenceReturn, None, None),
            (Effect::Call, None, None),
        ] {
            let state = last(text, &with("G51.1", &[effect]));
            assert_eq!(state.position('X'), x.map(dec), "{effect:?}");
            assert_eq!(state.position('Y'), y.map(dec), "{effect:?}");
            assert_eq!(state.moves(), effect == Effect::ReferenceReturn);
        }
    }

    #[test]
    fn it_clamps_its_axes() {
        let clamp = |on| {
            Code::new()
                .with_effect(Effect::AxisClamp(on))
                .unwrap()
                .with_clamp_axes(['A'])
                .unwrap()
        };
        let dialect = Dialect::fanuc_mill()
            .with_code('M', dec("10.1"), clamp(true))
            .unwrap()
            .with_code('M', dec("70000"), clamp(false))
            .unwrap();
        assert_eq!(last("M10.1", &dialect).clamped('A'), Some(true));
        assert_eq!(last("M10.1\nM70000", &dialect).clamped('A'), Some(false));
        assert_eq!(last("M10", &dialect).clamped('A'), None);
    }

    #[test]
    fn queries_and_statistics_read_it() {
        let dialect = with("G2.4", &[Effect::Motion(Motion::ArcClockwise)]);
        let program = Program::new("G2.4 X1\nG2.5 X1\nX2\nG02.40", dialect).unwrap();
        let lines: Vec<_> = motion_mode_lines(program.lines())
            .map(|line| line.index())
            .collect();
        assert_eq!(lines, [0, 3]);

        let dialect = with("M6.1", &[Effect::ToolChange]);
        let program = Program::new("T1\nM6.1\nT2 M6.2\nT3 M06.10", dialect).unwrap();
        let loads: Vec<_> = tool_loads(program.lines())
            .map(|load| (load.line().index(), load.tool()))
            .collect();
        assert_eq!(loads, [(1, Some(1)), (3, Some(3))]);

        // The word of a line with `speed-limit` is not a speed (T-2.3).
        let dialect = with("G92.5", &[Effect::SpeedLimit]);
        let program = Program::new("G92.5 S3000\nS500 M3", dialect).unwrap();
        let speeds = statistics(program.lines()).speeds().unwrap();
        assert_eq!((*speeds.start(), *speeds.end()), (dec("500"), dec("500")));
    }
}

#[cfg(feature = "lint")]
mod lint {
    use super::{also, dec, with};
    use nclex::dialect::{Code, Dialect};
    use nclex::lint::lint;
    use nclex::modal::{Effect, Plane, Spindle};
    use nclex::program::Program;

    fn found(text: &str, dialect: Dialect) -> Vec<String> {
        let program = Program::new(format!("%\n{text}\nM30\n%\n"), dialect).unwrap();
        lint(&program)
            .diagnostics()
            .iter()
            .map(|d| format!("{} {}", d.code(), d.message()))
            .collect()
    }

    #[test]
    fn rules_for_codes_of_one_line_read_it() {
        let dialect = with("G17.1", &[Effect::Plane(Plane::YZ)]);
        assert_eq!(
            found("G17 G17.1", dialect),
            ["modal-group-conflict G17 and G17.1 are both in modal group plane"]
        );
        let dialect = with("G51.1", &[Effect::NoMove]);
        assert_eq!(
            found("M3 S100\nG1 G51.1 X0 F10.", dialect),
            ["axis-words-conflict G1 and G51.1 both take the axis words"]
        );
        // Several of them, more than the summary of a line keeps.
        let dialect = with("G51.1", &[Effect::NoMove]);
        assert_eq!(
            found(
                "M3 S100\nG21 G17 G90 G40 G49 G80 G94 G54 G64 G1 G51.1 X0 F10.",
                dialect
            ),
            ["axis-words-conflict G1 and G51.1 both take the axis words"]
        );
    }

    #[test]
    fn a_message_names_it() {
        // `M3.1` is the only code that starts the spindle.
        let dialect = Dialect::fanuc_mill()
            .with_code('M', dec("3"), Code::new())
            .unwrap()
            .with_code('M', dec("4"), Code::new())
            .unwrap();
        let dialect = also(dialect, "M3.1", &[Effect::Spindle(Spindle::Clockwise)]);
        assert_eq!(
            found("G1 X1. F100.", dialect.clone()),
            ["cutting-without-spindle feed move before M03.1 starts the spindle"]
        );
        assert_eq!(
            found("M3.1 S100\nG1 X1. F100.", dialect),
            Vec::<String>::new()
        );
    }

    /// Rules that ask whether a line has an effect (section 3 of the lint
    /// specification) see it: here the program end and the tool change.
    #[test]
    fn rules_for_the_effects_of_a_line_read_it() {
        let ends = with("M30.1", &[Effect::ProgramEnd]);
        let changes = with("M6.1", &[Effect::ToolChange]);
        let codes = |text: &str, dialect: &Dialect| -> Vec<String> {
            let program = Program::new(format!("%\n{text}\n%\n"), dialect.clone()).unwrap();
            let summary = lint(&program);
            let found = summary.diagnostics().iter();
            found.map(|d| d.message().to_owned()).collect()
        };
        assert_eq!(codes("M30.1", &ends), Vec::<String>::new());
        assert_eq!(codes("G0", &ends), ["no M02, M30 or M30.1 in the program"]);
        assert_eq!(
            codes("T1\nM6.1\nG0 X1.\nM30", &changes),
            Vec::<String>::new()
        );
        assert_eq!(
            codes("T1\nG0 X1.\nM30", &changes),
            ["T word without M06 before the next motion"]
        );
    }

    /// Issue #92: an arc after a mirror image is judged from where the tool
    /// is, once the dialect says what the axis words are.
    #[test]
    fn an_arc_after_a_mirror_image_is_judged_from_the_position() {
        let text = "G21 G90 G17 G94 G54\nM3 S1000\nG0 X5. Y0. Z5.\nG1 Z3. F1200.\n\
                    G51.1 X0 Y0\nG3 X0. Y5. I-5. J0. F1200.";
        let before = with("G51.1", &[]);
        assert_eq!(found(text, before).len(), 1);
        assert_eq!(
            found(text, with("G51.1", &[Effect::NoMove])),
            Vec::<String>::new()
        );
    }
}

#[cfg(feature = "serde")]
mod file {
    use super::dec;
    use nclex::dialect::Dialect;
    use nclex::modal::Effect;

    const HEAD: &str = "format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = ";

    fn shop(rest: &str) -> Result<Dialect, String> {
        let revision = Dialect::built_in_revision("fanuc-mill").unwrap();
        toml::from_str(&format!("{HEAD}{revision}\n{rest}")).map_err(|error| error.to_string())
    }

    #[test]
    fn a_file_gives_it_effects_and_keeps_them() {
        let dialect = shop("[add.G]\n\"51.1\" = { effects = [\"no-move\"] }\n").unwrap();
        let entry = dialect.code('G', dec("51.1")).unwrap();
        assert!(entry.effects().contains(Effect::NoMove));
        let text = toml::to_string(&dialect).unwrap();
        assert_eq!(toml::from_str::<Dialect>(&text).unwrap(), dialect);
    }

    #[test]
    fn a_file_cannot_make_it_a_cycle() {
        for code in ["73.7", "65536"] {
            let error = shop(&format!(
                "[add.G]\n\"{code}\" = {{ effects = [\"cycle\"] }}\n"
            ))
            .unwrap_err();
            assert!(
                error.contains(&format!(
                    "add.G: G{code}: G{code} cannot be a canned cycle: \
                     only an integer code from 0 to 65535 can"
                )),
                "{error}"
            );
        }
        // Another error of the entry is still told.
        let error = shop("[add.G]\n\"51.1\" = { effects = [\"mirror\"] }\n").unwrap_err();
        assert!(error.contains("unknown effect \"mirror\""), "{error}");
    }
}
