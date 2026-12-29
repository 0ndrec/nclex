//! Lint specification, section 4: the modal rules (N-4.1 to N-4.10).
#![cfg(feature = "lint")]

use nclex::dialect::{Code, Dialect, WordRole};
use nclex::lint::{
    CompWithoutOffset, CuttingWithoutSpindle, CycleWithoutCancel, Diagnostic, FeedMissing,
    IncrementalNotRestored, LengthCompWithoutOffset, Lint, MissingDelimiter, MissingProgramEnd,
    Rule, Severity, SpeedWithoutSpindle, ToolNotChanged, lint,
};
use nclex::modal::{Compensation, Distance, Effect, LengthCompensation, Spindle};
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

fn run(rule: impl Rule + 'static, source: &str) -> Found {
    run_in(rule, Dialect::fanuc_mill(), source)
}

/// The lines a rule reports on, under `fanuc-mill`.
fn lines(rule: impl Rule + 'static, source: &str) -> Vec<Option<usize>> {
    run(rule, source)
        .into_iter()
        .map(|(line, ..)| line)
        .collect()
}

fn one(line: Option<usize>, severity: Severity, code: &str, message: &str) -> Found {
    vec![(line, severity, code.to_owned(), message.to_owned())]
}

const NONE: [Option<usize>; 0] = [];

// --------------------------------------------------------------------- N-4.1

#[test]
fn n4_1_compensation_without_an_offset() {
    assert_eq!(
        run(CompWithoutOffset::default(), "G41 X1\n"),
        one(
            Some(0),
            Severity::Warning,
            "comp-without-offset",
            "cutter compensation without a D word"
        )
    );
    // Has the code: by value.
    assert_eq!(
        lines(CompWithoutOffset::default(), "G0 X0\nG042 X1\nG41.0 Y1\n"),
        [Some(1), Some(2)]
    );
    assert_eq!(
        lines(CompWithoutOffset::default(), "G41.1 X1\nG40 X1\nG#1 X1\n"),
        NONE
    );
}

#[test]
fn n4_1_an_offset_on_the_line_or_in_the_state() {
    assert_eq!(lines(CompWithoutOffset::default(), "G41 D1 X1\n"), NONE);
    assert_eq!(
        lines(CompWithoutOffset::default(), "D1\nG40\nG42 X1\n"),
        NONE
    );
    // A D word with an expression is on the line, whatever its value.
    assert_eq!(lines(CompWithoutOffset::default(), "G41 D#1 X1\n"), NONE);
    // An expression leaves the offset of the state unknown (M-2.5).
    assert_eq!(
        lines(CompWithoutOffset::default(), "D#1\nG41 X1\n"),
        [Some(1)]
    );
}

#[test]
fn n4_1_the_dialects_address() {
    let shop = Dialect::fanuc_mill()
        .with_address(WordRole::RadiusOffset, 'Q')
        .unwrap();
    assert_eq!(
        run_in(
            CompWithoutOffset::default(),
            shop.clone(),
            "G41 D1 X1\nG41 Q1 X1\n"
        ),
        one(
            Some(0),
            Severity::Warning,
            "comp-without-offset",
            "cutter compensation without a Q word"
        )
    );
}

// --------------------------------------------------------------------- N-4.2

#[test]
fn n4_2_length_compensation_without_an_offset() {
    assert_eq!(
        run(LengthCompWithoutOffset::default(), "G43 Z1\n"),
        one(
            Some(0),
            Severity::Warning,
            "length-comp-without-offset",
            "G43/G44 without an H word"
        )
    );
    assert_eq!(
        lines(LengthCompWithoutOffset::default(), "G44 Z1\nG043 H1 Z1\n"),
        [Some(0)]
    );
    // The state does not count: only a word on the line.
    assert_eq!(
        lines(LengthCompWithoutOffset::default(), "H1\nG43 Z1\n"),
        [Some(1)]
    );
    assert_eq!(
        lines(LengthCompWithoutOffset::default(), "G43 H#1 Z1\nG49\n"),
        NONE
    );
}

#[test]
fn n4_2_the_dialects_address() {
    let shop = Dialect::fanuc_mill()
        .with_address(WordRole::LengthOffset, 'Q')
        .unwrap();
    let found = run_in(LengthCompWithoutOffset::default(), shop, "G43 H1 Z1\n");
    assert_eq!(found[0].3, "G43/G44 without an Q word");
    assert_eq!(found.len(), 1);
}

// --------------------------------------------------------------------- N-4.3

#[test]
fn n4_3_the_first_cut_with_the_spindle_stopped() {
    assert_eq!(
        run(CuttingWithoutSpindle::default(), "G0 X1\nG1 X2 F100\n"),
        one(
            Some(1),
            Severity::Warning,
            "cutting-without-spindle",
            "feed move before M03/M04 starts the spindle"
        )
    );
    // A canned cycle cuts; a rapid move does not decide.
    assert_eq!(
        lines(
            CuttingWithoutSpindle::default(),
            "G0 X1\nG81 X1 Z-1 R1 F1\n"
        ),
        [Some(1)]
    );
    assert_eq!(
        lines(CuttingWithoutSpindle::default(), "G0 X1\nG0 Y1\n"),
        NONE
    );
}

#[test]
fn n4_3_only_the_first_cut_decides() {
    assert_eq!(
        lines(CuttingWithoutSpindle::default(), "G1 X1 F1\nG1 X2\n"),
        [Some(0)]
    );
    assert_eq!(
        lines(
            CuttingWithoutSpindle::default(),
            "M3 S100\nG1 X1 F1\nM5\nG1 X2\n"
        ),
        NONE
    );
    assert_eq!(
        lines(CuttingWithoutSpindle::default(), "M4\nG2 X1 R1 F1\n"),
        NONE
    );
    // The spindle of the cut's own state decides.
    assert_eq!(
        lines(CuttingWithoutSpindle::default(), "M3\nM5\nG1 X1 F1\n"),
        [Some(2)]
    );
    assert_eq!(
        lines(CuttingWithoutSpindle::default(), "G1 X1 F1 M3\n"),
        NONE
    );
}

// --------------------------------------------------------------------- N-4.4

#[test]
fn n4_4_a_speed_with_the_spindle_stopped() {
    assert_eq!(
        run(SpeedWithoutSpindle::default(), "S1000\n"),
        one(
            Some(0),
            Severity::Info,
            "speed-without-spindle",
            "S word without M03/M04 on the block"
        )
    );
    assert_eq!(
        lines(
            SpeedWithoutSpindle::default(),
            "S1000 M3\nS1 M04\nM5\nS#1\n"
        ),
        [Some(3)]
    );
    assert_eq!(lines(SpeedWithoutSpindle::default(), "M3\nS2000\n"), NONE);
}

#[test]
fn n4_4_a_code_without_the_effect_starts_nothing() {
    // `M3` known but without `spindle-cw`: only `M4` starts the spindle.
    let quiet = Dialect::fanuc_mill()
        .with_code('M', "3".parse().unwrap(), Code::new())
        .unwrap();
    assert_eq!(
        run_in(SpeedWithoutSpindle::default(), quiet.clone(), "S100 M3\n"),
        one(
            Some(0),
            Severity::Info,
            "speed-without-spindle",
            "S word without M04 on the block"
        )
    );
    assert_eq!(
        run_in(SpeedWithoutSpindle::default(), quiet, "S100 M4\n"),
        Found::new()
    );
}

#[test]
fn n4_4_the_dialects_address() {
    let shop = Dialect::fanuc_mill()
        .with_address(WordRole::Speed, 'Q')
        .unwrap();
    let found = run_in(SpeedWithoutSpindle::default(), shop, "S100\nQ100\n");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, Some(1));
    assert_eq!(found[0].3, "Q word without M03/M04 on the block");
}

// --------------------------------------------------------------------- N-4.5

#[test]
fn n4_5_a_program_that_ends_incremental() {
    assert_eq!(
        run(IncrementalNotRestored::default(), "G90\nG91 G0 X1\n"),
        one(
            Some(1),
            Severity::Warning,
            "incremental-not-restored",
            "program ends in G91 (G90 is never restored)"
        )
    );
    // The last line, whatever it holds.
    assert_eq!(
        lines(IncrementalNotRestored::default(), "G91\nG0 X1\n\n(end)\n"),
        [Some(3)]
    );
    assert_eq!(lines(IncrementalNotRestored::default(), "G91\nG90\n"), NONE);
    assert_eq!(lines(IncrementalNotRestored::default(), ""), NONE);
}

fn distance(dialect: Dialect, code: &str, mode: Distance) -> Dialect {
    let entry = Code::new().with_effect(Effect::Distance(mode)).unwrap();
    dialect
        .with_code('G', code.parse().unwrap(), entry)
        .unwrap()
}

/// A dialect as `generic-iso` but without its distance codes `G90` and `G91`.
fn without_distance() -> Dialect {
    Dialect::new("shop")
        .unwrap()
        .without_code('G', "90".parse().unwrap())
        .unwrap()
        .without_code('G', "91".parse().unwrap())
        .unwrap()
}

#[test]
fn n4_5_the_lowest_codes_of_the_dialect() {
    let found = run_in(
        IncrementalNotRestored::default(),
        Dialect::new("shop").unwrap(),
        "G91\n",
    );
    assert_eq!(found[0].3, "program ends in G91 (G90 is never restored)");

    let shop = distance(without_distance(), "191", Distance::Incremental);
    let shop = distance(shop, "7", Distance::Incremental);
    let shop = distance(shop, "190", Distance::Absolute);
    let found = run_in(IncrementalNotRestored::default(), shop, "G191\n");
    assert_eq!(found[0].3, "program ends in G07 (G190 is never restored)");

    let one_way = distance(without_distance(), "91", Distance::Incremental);
    let found = run_in(IncrementalNotRestored::default(), one_way, "G91\n");
    assert_eq!(
        found[0].3,
        "program ends in G91 (no code restores absolute)"
    );
}

// --------------------------------------------------------------------- N-4.6

#[test]
fn n4_6_the_first_feed_move_without_a_feed() {
    assert_eq!(
        run(FeedMissing::default(), "G0 X1\nG1 X2\n"),
        one(
            Some(1),
            Severity::Error,
            "feed-missing",
            "feed move with no F word in effect"
        )
    );
    assert_eq!(
        lines(FeedMissing::default(), "G0 X1\nG3 X2 R1\nG1 X3\n"),
        [Some(1)]
    );
    assert_eq!(lines(FeedMissing::default(), "F100\nG1 X1\nG1 X2\n"), NONE);
    assert_eq!(lines(FeedMissing::default(), "G1 X1 F100\nG1 X2\n"), NONE);
}

#[test]
fn n4_6_a_feed_word_is_in_effect_whatever_its_value() {
    // The feed is unknown (M-2.5), not missing.
    for source in [
        "F#1\nG1 X1\n",
        "F100\nF#1\nG1 X1\n",
        "G0 X1 F[#1*2]\nG1 X2\nG1 X3\n",
        "g1 x1 f#1\n",
        "/F#1\nG2 X1 R1\n",
        "F1234567890123456789\nG1 X1\n",
    ] {
        assert_eq!(lines(FeedMissing::default(), source), NONE, "{source:?}");
    }
    // The words of lines without effect (M-2.4) do not count, nor do those of
    // a later line.
    for source in [
        "(F#1)\nG1 X1\n",
        "F100 %\nG1 X1\n",
        "F#1 %\nG1 X1\n",
        "#1=100\nG1 X1\nF#1\n",
    ] {
        assert_eq!(
            lines(FeedMissing::default(), source),
            [Some(1)],
            "{source:?}"
        );
    }
}

#[test]
fn n4_6_the_dialect_names_the_feed_word() {
    let shop = Dialect::fanuc_mill()
        .with_address(WordRole::Feed, 'E')
        .unwrap();
    let found = |source| run_in(FeedMissing::default(), shop.clone(), source);
    assert_eq!(found("E#1\nG1 X1\n"), Found::new());
    assert_eq!(
        found("F#1\nG1 X1\n"),
        one(
            Some(1),
            Severity::Error,
            "feed-missing",
            "feed move with no E word in effect"
        )
    );
    let none = Dialect::fanuc_mill()
        .with_address(WordRole::Feed, None)
        .unwrap();
    assert_eq!(
        run_in(FeedMissing::default(), none, "F#1\nG1 X1\n"),
        Found::new()
    );
}

#[test]
fn n4_6_a_canned_cycle_does_not_decide() {
    assert_eq!(
        lines(FeedMissing::default(), "G81 X1 Z-1 R1\nG80\nG1 X2\n"),
        [Some(2)]
    );
}

// --------------------------------------------------------------------- N-4.7

#[test]
fn n4_7_a_tool_word_without_m6_before_the_next_motion() {
    assert_eq!(
        run(ToolNotChanged::default(), "T1\nG0 X1\nG0 X2\n"),
        one(
            Some(0),
            Severity::Info,
            "tool-not-changed",
            "T word without M06 before the next motion"
        )
    );
    // The latest tool word is the pending one.
    assert_eq!(
        lines(ToolNotChanged::default(), "T1\nT2\nG0 X1\n"),
        [Some(1)]
    );
    // A line with a tool word and a motion is pending, not reported at once.
    assert_eq!(
        lines(ToolNotChanged::default(), "T1 G0 X1\nG0 X2\n"),
        [Some(0)]
    );
    assert_eq!(
        lines(ToolNotChanged::default(), "T1 M6\nG0 X1\nT2\nM06\nG0 X2\n"),
        NONE
    );
    // Still pending at the end: not reported.
    assert_eq!(lines(ToolNotChanged::default(), "G0 X1\nT1\n"), NONE);
}

#[test]
fn n4_7_only_when_a_code_changes_tools() {
    assert_eq!(
        run_in(
            ToolNotChanged::default(),
            Dialect::fanuc_turn(),
            "T0101\nG0 X1\n"
        ),
        Found::new()
    );
    // `M6` known, but without the effect `tool-change`.
    let turret = Dialect::fanuc_mill()
        .with_code('M', "6".parse().unwrap(), Code::new())
        .unwrap();
    assert_eq!(
        run_in(ToolNotChanged::default(), turret, "T1\nG0 X1\n"),
        Found::new()
    );
}

// --------------------------------------------------------------------- N-4.8

#[test]
fn n4_8_a_program_without_m2_or_m30() {
    assert_eq!(
        run(MissingProgramEnd::default(), "G0 X1\nM3\n"),
        one(
            None,
            Severity::Warning,
            "missing-program-end",
            "no M02 or M30 in the program"
        )
    );
    assert_eq!(lines(MissingProgramEnd::default(), ""), [None]);
    assert_eq!(lines(MissingProgramEnd::default(), "M#1\nM30.5\n"), [None]);
    for ends in [
        "M30\n",
        "G0 X1 M2\n",
        "M02\n",
        "M030.0\n",
        "/M30\n",
        "M30\nG0 X1\n",
    ] {
        assert_eq!(lines(MissingProgramEnd::default(), ends), NONE, "{ends:?}");
    }
}

/// A code is found wherever it stands on its line, however many codes come
/// before it, and on a line of any kind.
#[test]
fn n4_codes_after_many_others_and_on_any_line() {
    let many = "G17 G90 G94 G21 G40 G49 G80 G54 G98 G0 M8 M9 ";
    assert_eq!(
        lines(CompWithoutOffset::default(), &format!("{many}G41 X1\n")),
        [Some(0)]
    );
    assert_eq!(
        lines(
            LengthCompWithoutOffset::default(),
            &format!("{many}G43 Z1\n")
        ),
        [Some(0)]
    );
    assert_eq!(
        lines(SpeedWithoutSpindle::default(), &format!("{many}M3 S100\n")),
        NONE
    );
    assert_eq!(
        lines(ToolNotChanged::default(), &format!("T1 {many}M6\nG0 X1\n")),
        NONE
    );
    for ends in [
        format!("{many}M30\n"),
        "% M30\n".to_owned(),
        "O1 M30\n".to_owned(),
    ] {
        assert_eq!(lines(MissingProgramEnd::default(), &ends), NONE, "{ends:?}");
    }
}

// --------------------------------------------------------------------- N-4.9

#[test]
fn n4_9_a_program_without_its_delimiter() {
    assert_eq!(
        run(MissingDelimiter::default(), "G0 X1\nM30\n"),
        one(
            None,
            Severity::Warning,
            "missing-delimiter",
            "program has no % delimiter line"
        )
    );
    assert_eq!(lines(MissingDelimiter::default(), ""), [None]);
    // In a comment the character is not a delimiter.
    assert_eq!(lines(MissingDelimiter::default(), "(%)\nM30\n"), [None]);
    assert_eq!(
        lines(MissingDelimiter::default(), "%\nG0 X1\nM30\n%\n"),
        NONE
    );
    assert_eq!(lines(MissingDelimiter::default(), "G0 X1\n% (end)\n"), NONE);
}

#[test]
fn n4_9_the_first_delimiter_of_the_dialect() {
    let two = Dialect::fanuc_mill()
        .with_program_delimiters(['$', '%'])
        .unwrap();
    // The delimiters are a set: the first is the lowest character.
    let found = run_in(MissingDelimiter::default(), two.clone(), "%\nM30\n");
    assert_eq!(found[0].3, "program has no $ delimiter line");
    assert_eq!(
        run_in(MissingDelimiter::default(), two, "$\nM30\n"),
        Found::new()
    );

    let none = Dialect::fanuc_mill().with_program_delimiters([]).unwrap();
    assert_eq!(
        run_in(MissingDelimiter::default(), none, "M30\n"),
        Found::new()
    );
}

// --------------------------------------------------------------------- N-4.10

#[test]
fn n4_10_a_cycle_still_active_at_the_end() {
    assert_eq!(
        run(CycleWithoutCancel::default(), "G83 X1 Z-1 R1 Q1 F1\nX2\n\n"),
        one(
            Some(2),
            Severity::Warning,
            "cycle-without-cancel",
            "canned cycle G83 is never cancelled by G80"
        )
    );
    assert_eq!(
        lines(CycleWithoutCancel::default(), "G81 X1 Z-1 R1 F1\nG80\n"),
        NONE
    );
    // Another motion mode ends the cycle too.
    assert_eq!(
        lines(CycleWithoutCancel::default(), "G81 X1 Z-1 R1 F1\nG0 X2\n"),
        NONE
    );
}

// --------------------------------------------------------------------- all

#[test]
fn n4_a_whole_program_in_order() {
    let source = "T1\nS1000\nG41 G43 X1\nG91 G1 X1\nG81 X1 Z-1 R1\n";
    let program = Program::new(source, Dialect::fanuc_mill()).unwrap();
    let summary = lint(&program);
    let found: Vec<_> = summary
        .diagnostics()
        .iter()
        .map(|d| (d.line(), d.severity(), d.code()))
        .collect();
    assert_eq!(
        found,
        [
            (None, Severity::Warning, "missing-delimiter"),
            (None, Severity::Warning, "missing-program-end"),
            (Some(0), Severity::Info, "tool-not-changed"),
            (Some(1), Severity::Info, "speed-without-spindle"),
            (Some(2), Severity::Warning, "comp-without-offset"),
            (Some(2), Severity::Warning, "length-comp-without-offset"),
            (Some(3), Severity::Error, "feed-missing"),
            (Some(3), Severity::Warning, "cutting-without-spindle"),
            (Some(4), Severity::Warning, "cycle-without-cancel"),
            (Some(4), Severity::Warning, "incremental-not-restored"),
        ]
    );
    assert_eq!(
        (summary.errors(), summary.warnings(), summary.infos()),
        (1, 7, 2)
    );
}

#[test]
fn n4_rules_codes() {
    let rules: [(Box<dyn Rule>, &str); 10] = [
        (
            Box::new(CompWithoutOffset::default()),
            "comp-without-offset",
        ),
        (
            Box::new(LengthCompWithoutOffset::default()),
            "length-comp-without-offset",
        ),
        (
            Box::new(CuttingWithoutSpindle::default()),
            "cutting-without-spindle",
        ),
        (
            Box::new(SpeedWithoutSpindle::default()),
            "speed-without-spindle",
        ),
        (
            Box::new(IncrementalNotRestored::default()),
            "incremental-not-restored",
        ),
        (Box::new(FeedMissing::default()), "feed-missing"),
        (Box::new(ToolNotChanged::default()), "tool-not-changed"),
        (
            Box::new(MissingProgramEnd::default()),
            "missing-program-end",
        ),
        (Box::new(MissingDelimiter::default()), "missing-delimiter"),
        (
            Box::new(CycleWithoutCancel::default()),
            "cycle-without-cancel",
        ),
    ];
    for (rule, code) in rules {
        assert_eq!(rule.codes(), [code]);
    }
}

#[test]
fn n4_selection_runs_only_the_chosen_rule() {
    let program = Program::new("G1 X1\n", Dialect::fanuc_mill()).unwrap();
    let summary = Lint::new().only(["feed-missing"]).run(&program);
    let codes: Vec<_> = summary.diagnostics().iter().map(Diagnostic::code).collect();
    assert_eq!(codes, ["feed-missing"]);
}

// ---------------------------------------------------------------- N-1.5

/// A code of `effects`.
fn code_of(effects: &[Effect]) -> Code {
    effects
        .iter()
        .try_fold(Code::new(), |code, &effect| code.with_effect(effect))
        .unwrap()
}

/// `fanuc-mill` with the effects lint asks for moved to codes of other
/// numbers, as a control of a shop's own might have them: the codes of 0.3
/// are known but have none.
fn moved() -> Dialect {
    let mut dialect = Dialect::fanuc_mill();
    for (address, code) in [
        ('G', "41"),
        ('G', "43"),
        ('G', "44"),
        ('G', "80"),
        ('M', "2"),
        ('M', "3"),
        ('M', "4"),
        ('M', "6"),
        ('M', "30"),
    ] {
        dialect = dialect
            .with_code(address, code.parse().unwrap(), Code::new())
            .unwrap();
    }
    for (address, code, effects) in [
        ('G', "141", &[Effect::Compensation(Compensation::Left)][..]),
        (
            'G',
            "143",
            &[Effect::LengthCompensation(LengthCompensation::Positive)],
        ),
        (
            'G',
            "144",
            &[Effect::LengthCompensation(LengthCompensation::Negative)],
        ),
        ('G', "180", &[Effect::CancelCycle]),
        ('M', "13", &[Effect::Spindle(Spindle::Clockwise)]),
        ('M', "14", &[Effect::Spindle(Spindle::CounterClockwise)]),
        ('M', "99", &[Effect::ProgramEnd]),
        ('M', "102", &[Effect::ProgramEnd]),
        ('M', "106", &[Effect::ToolChange]),
        (
            'M',
            "130",
            &[Effect::Spindle(Spindle::Stopped), Effect::ProgramEnd],
        ),
    ] {
        dialect = dialect
            .with_code(address, code.parse().unwrap(), code_of(effects))
            .unwrap();
    }
    dialect
}

/// The messages of `rule` on `source` under `dialect`.
fn messages(rule: impl Rule + 'static, dialect: Dialect, source: &str) -> Vec<String> {
    run_in(rule, dialect, source)
        .into_iter()
        .map(|(.., message)| message)
        .collect()
}

/// The lines `rule` reports on under [`moved`].
fn lines_moved(rule: impl Rule + 'static, source: &str) -> Vec<Option<usize>> {
    run_in(rule, moved(), source)
        .into_iter()
        .map(|(line, ..)| line)
        .collect()
}

#[test]
fn n1_5_rules_know_codes_by_their_effects() {
    // N-4.1: G141 compensates, G41 does nothing.
    assert_eq!(
        lines_moved(CompWithoutOffset::default(), "G41 X1\nG141 X1\n"),
        [Some(1)]
    );
    // N-4.2.
    assert_eq!(
        lines_moved(LengthCompWithoutOffset::default(), "G43 Z1\nG144 Z1\n"),
        [Some(1)]
    );
    // N-4.3: M3 starts nothing, M13 starts the spindle.
    assert_eq!(
        lines_moved(CuttingWithoutSpindle::default(), "M3\nG1 X1 F100\n"),
        [Some(1)]
    );
    assert_eq!(
        lines_moved(CuttingWithoutSpindle::default(), "M13\nG1 X1 F100\n"),
        NONE
    );
    // N-4.4.
    assert_eq!(
        lines_moved(SpeedWithoutSpindle::default(), "S1 M3\nS1 M14\n"),
        [Some(0)]
    );
    // N-4.7: M6 changes nothing, M106 changes the tool.
    assert_eq!(
        lines_moved(ToolNotChanged::default(), "T1 M6\nG0 X1\nT2 M106\nG0 X2\n"),
        [Some(0)]
    );
    // N-4.8: M30 ends nothing here, M102 ends the program.
    assert_eq!(lines_moved(MissingProgramEnd::default(), "M30\n"), [None]);
    assert_eq!(lines_moved(MissingProgramEnd::default(), "M102\n"), NONE);
    // N-4.10: G180 cancels the cycle, G80 does not.
    assert_eq!(
        lines_moved(CycleWithoutCancel::default(), "G81 X1 Z-1 R1 F1\nG80\n"),
        [Some(1)]
    );
    assert_eq!(
        lines_moved(CycleWithoutCancel::default(), "G81 X1 Z-1 R1 F1\nG180\n"),
        NONE
    );
}

#[test]
fn n1_5_messages_name_the_dialects_codes() {
    assert_eq!(
        messages(LengthCompWithoutOffset::default(), moved(), "G143 Z1\n"),
        ["G143/G144 without an H word"]
    );
    // generic-iso has G43 and no G44.
    assert_eq!(
        messages(
            LengthCompWithoutOffset::default(),
            Dialect::generic_iso(),
            "G43 Z1\n"
        ),
        ["G43 without an H word"]
    );
    assert_eq!(
        messages(CuttingWithoutSpindle::default(), moved(), "G1 X1 F100\n"),
        ["feed move before M13/M14 starts the spindle"]
    );
    assert_eq!(
        messages(SpeedWithoutSpindle::default(), moved(), "S100\n"),
        ["S word without M13/M14 on the block"]
    );
    assert_eq!(
        messages(ToolNotChanged::default(), moved(), "T1\nG0 X1\n"),
        ["T word without M106 before the next motion"]
    );
    // The dialect's tool address.
    let by_q = moved().with_address(WordRole::Tool, 'Q').unwrap();
    assert_eq!(
        messages(ToolNotChanged::default(), by_q, "Q1\nG0 X1\n"),
        ["Q word without M106 before the next motion"]
    );
    assert_eq!(
        messages(MissingProgramEnd::default(), moved(), "G0 X1\n"),
        ["no M99, M102 or M130 in the program"]
    );
    let one_end = Dialect::fanuc_mill()
        .with_code('M', "2".parse().unwrap(), Code::new())
        .unwrap();
    assert_eq!(
        messages(MissingProgramEnd::default(), one_end, "G0 X1\n"),
        ["no M30 in the program"]
    );
    assert_eq!(
        messages(CycleWithoutCancel::default(), moved(), "G81 X1 Z-1 R1 F1\n"),
        ["canned cycle G81 is never cancelled by G180"]
    );
    let no_cancel = Dialect::fanuc_mill()
        .with_code('G', "80".parse().unwrap(), Code::new())
        .unwrap();
    assert_eq!(
        messages(
            CycleWithoutCancel::default(),
            no_cancel,
            "G81 X1 Z-1 R1 F1\n"
        ),
        ["canned cycle G81 is never cancelled (no code cancels it)"]
    );
}

#[test]
fn n1_5_a_rule_that_asks_for_a_missing_effect_does_not_run() {
    // No code starts the spindle.
    let no_start = Dialect::fanuc_mill()
        .with_code('M', "3".parse().unwrap(), Code::new())
        .and_then(|d| d.with_code('M', "4".parse().unwrap(), Code::new()))
        .unwrap();
    assert_eq!(
        run_in(
            CuttingWithoutSpindle::default(),
            no_start.clone(),
            "G1 X1 F100\n"
        ),
        Found::new()
    );
    assert_eq!(
        run_in(SpeedWithoutSpindle::default(), no_start, "S100\n"),
        Found::new()
    );
    // No code ends the program.
    let no_end = Dialect::fanuc_mill()
        .with_code('M', "2".parse().unwrap(), Code::new())
        .and_then(|d| d.with_code('M', "30".parse().unwrap(), Code::new()))
        .unwrap();
    assert_eq!(
        run_in(MissingProgramEnd::default(), no_end.clone(), "G0 X1\n"),
        Found::new()
    );
    assert_eq!(
        run_in(MissingProgramEnd::default(), no_end, ""),
        Found::new()
    );
}
