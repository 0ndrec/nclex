//! The cost of lint against the walk of states (N-2.7), measured in one
//! process on generated programs. Each built-in rule alone may add at most its
//! budget, as a share of the walk, so that one rule's hidden work per line
//! shows up here even when the total stays under its bound; one program has no
//! delimiter, program end or tool, so that no rule is done early, and one has a
//! dialect with clamp codes, so that `clamped-axis-moves` judges its lines.
//!
//! The tests look for work out of proportion, not for the last per cent: the
//! budgets are two to three times what the rules take, and a measure over its
//! bound is taken again once before the test fails, so that a busy machine
//! does not fail it.
//!
//! Timing needs an optimised build: in a debug build the tests are ignored.
//! Run them with `cargo test --release --features lint --test lint_cost`.
#![cfg(feature = "lint")]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::hint::black_box;
use std::io::Write as _;
use std::time::Instant;

use nclex::dialect::{Code, Dialect};
use nclex::lint::{
    ArcProblems, AxisWordsConflict, ClampedAxisMoves, CompWithoutOffset, CuttingWithoutSpindle,
    CycleWithoutCancel, DuplicateAddress, FeedMissing, ImpliedPoint, IncrementalNotRestored,
    LengthCompWithoutOffset, Lint, MissingDelimiter, MissingProgramEnd, ModalGroupConflict,
    ParseIssues, Rule, SpeedWithoutSpindle, TooManyMCodes, ToolNotChanged, UnknownCode,
    ZeroRadiusArc,
};
use nclex::modal::Effect;
use nclex::program::Program;
use nclex::state::states;

/// Lines of each generated program.
const LINES: usize = 20_000;

/// The most lint may take, as a multiple of the walk (N-2.7).
const BOUND: f64 = 2.5;

/// The best of this many runs is taken as a time.
const RUNS: usize = 15;

/// A fixed pseudo-random sequence.
struct Sequence(u64);

impl Sequence {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % bound
    }

    /// A coordinate with three decimals, in -100..100.
    fn coordinate(&mut self) -> f64 {
        f64::from(u32::try_from(self.below(200_000)).unwrap()) / 1000.0 - 100.0
    }
}

/// Writes `value` with three decimals.
fn put(text: &mut String, address: char, value: f64) {
    write!(text, " {address}{value:.3}").unwrap();
}

/// A CAM-style milling program: linear moves and arcs, the arcs with centre
/// words (`ijk`) or a radius, their end points rounded as CAM rounds them.
fn cam(ijk: bool) -> String {
    let mut text = String::from("%\nO1000 (COST)\nG90 G54 G17 G21\nT1 M6\nS8000 M3\nG0 X0 Y0 Z5\n");
    let mut sequence = Sequence(6983);
    let (mut x, mut y) = (0.0_f64, 0.0_f64);
    for n in 1..LINES {
        write!(text, "N{n}").unwrap();
        if sequence.below(3) == 0 {
            let (i, j) = (sequence.coordinate() / 10.0, sequence.coordinate() / 10.0);
            let (cx, cy) = (x + i, y + j);
            let radius = i.hypot(j);
            let angle = f64::from(u32::try_from(sequence.below(628)).unwrap()) / 100.0;
            let (ex, ey) = (cx + radius * angle.cos(), cy + radius * angle.sin());
            text.push_str(if sequence.below(2) == 0 { " G2" } else { " G3" });
            put(&mut text, 'X', ex);
            put(&mut text, 'Y', ey);
            if ijk {
                put(&mut text, 'I', i);
                put(&mut text, 'J', j);
            } else {
                put(&mut text, 'R', radius + 0.01);
            }
            (x, y) = (ex, ey);
        } else {
            (x, y) = (sequence.coordinate(), sequence.coordinate());
            text.push_str(" G1");
            put(&mut text, 'X', x);
            put(&mut text, 'Y', y);
            put(&mut text, 'Z', sequence.coordinate() / 50.0);
        }
        if n % 40 == 0 {
            text.push_str(" F1200 (PASS)");
        }
        text.push('\n');
    }
    text.push_str("M30\n%\n");
    text
}

/// Moves alone: no delimiter, program end, tool or spindle, so that rules
/// waiting for one look at every line.
fn bare() -> String {
    let mut text = String::new();
    let mut sequence = Sequence(17);
    for _ in 0..LINES {
        text.push_str("G1");
        put(&mut text, 'X', sequence.coordinate());
        put(&mut text, 'Y', sequence.coordinate());
        text.push_str(" F500\n");
    }
    text
}

/// Lines dense in words: several `G` and `M` codes on every line, offsets,
/// expressions and comments; one line in twenty has something lint reports
/// (a repeated address, an unknown code, a character the lexer rejects, two
/// motion codes); the codes otherwise never conflict.
fn dense() -> String {
    const CODES: [&str; 10] = [
        "G0", "G21", "G17", "G40", "G43 H1", "G90", "G94", "M3", "M8", "M9",
    ];
    const PROBLEMS: [&str; 4] = ["X1", "G77", "@", "G1"];
    let mut text = String::from("%\nO2000\nT1 M6\n");
    let mut sequence = Sequence(42);
    for n in 0..LINES {
        write!(text, "N{n}").unwrap();
        for _ in 0..5 {
            text.push(' ');
            text.push_str(CODES[usize::try_from(sequence.below(10)).unwrap()]);
        }
        put(&mut text, 'X', sequence.coordinate());
        put(&mut text, 'Y', sequence.coordinate());
        text.push_str(" Z#1 F200 (NOTE)");
        if n % 20 == 0 {
            text.push(' ');
            text.push_str(PROBLEMS[usize::try_from(sequence.below(4)).unwrap()]);
        }
        text.push('\n');
    }
    text.push_str("M30\n%\n");
    text
}

/// A milling program whose `B` axis is clamped (`M10`) on almost every line,
/// written on each line at its position as some post-processors write it;
/// every fiftieth line unclamps it, turns it and clamps it again.
fn clamped() -> String {
    let mut text = String::from("%\nO3000\nT1 M6\nS6000 M3\nG0 X0 Y0 B0 M10\n");
    let mut sequence = Sequence(5);
    let mut b = 0;
    for n in 0..LINES {
        if n % 50 == 49 {
            b = (b + 15) % 360;
            writeln!(text, "M11\nG0 B{b}.\nM10").unwrap();
            continue;
        }
        text.push_str("G1");
        put(&mut text, 'X', sequence.coordinate());
        put(&mut text, 'Y', sequence.coordinate());
        writeln!(text, " B{b}. F800").unwrap();
    }
    text.push_str("M30\n%\n");
    text
}

/// `fanuc-mill` with `M10` and `M11` clamping and unclamping `B`.
fn clamping() -> Dialect {
    let clamp = |on| {
        Code::new()
            .with_effect(Effect::AxisClamp(on))
            .unwrap()
            .with_clamp_axes(['B'])
            .unwrap()
    };
    Dialect::fanuc_mill()
        .with_code('M', "10".parse().unwrap(), clamp(true))
        .unwrap()
        .with_code('M', "11".parse().unwrap(), clamp(false))
        .unwrap()
}

/// The best time of `RUNS` runs of `f`, in seconds.
fn best(mut f: impl FnMut() -> usize) -> f64 {
    (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            black_box(f());
            start.elapsed().as_secs_f64()
        })
        .fold(f64::INFINITY, f64::min)
}

/// The walk alone, in seconds.
fn walk(program: &Program) -> f64 {
    best(|| {
        let mut walk = states(program);
        let mut lines = 0;
        while walk.advance().is_some() {
            lines += 1;
        }
        lines
    })
}

/// `lint` with the rules `rules` gives, in seconds.
fn run(program: &Program, rules: impl Fn() -> Lint) -> f64 {
    best(|| rules().run(program).diagnostics().len())
}

/// The programs measured, each with the dialect it is linted under.
fn programs() -> Vec<(&'static str, Program)> {
    vec![
        (
            "cam-ijk",
            Program::new(cam(true), Dialect::fanuc_mill()).unwrap(),
        ),
        (
            "cam-r",
            Program::new(cam(false), Dialect::haas_mill()).unwrap(),
        ),
        ("bare", Program::new(bare(), Dialect::fanuc_mill()).unwrap()),
        (
            "dense",
            Program::new(dense(), Dialect::fanuc_mill()).unwrap(),
        ),
        ("clamped", Program::new(clamped(), clamping()).unwrap()),
    ]
}

/// One built-in rule and the most it may add, as a share of the walk.
struct Budget {
    name: &'static str,
    rule: fn() -> Box<dyn Rule>,
    share: f64,
}

/// Every built-in rule with its budget.
fn budgets() -> Vec<Budget> {
    macro_rules! budget {
        ($($rule:ident: $share:expr),* $(,)?) => {
            vec![$(Budget {
                name: stringify!($rule),
                rule: || Box::new($rule::default()),
                share: $share,
            }),*]
        };
    }
    budget![
        ParseIssues: 0.3,
        DuplicateAddress: 0.3,
        UnknownCode: 0.3,
        CompWithoutOffset: 0.3,
        LengthCompWithoutOffset: 0.3,
        CuttingWithoutSpindle: 0.3,
        SpeedWithoutSpindle: 0.3,
        IncrementalNotRestored: 0.3,
        FeedMissing: 0.3,
        ToolNotChanged: 0.3,
        MissingProgramEnd: 0.3,
        MissingDelimiter: 0.3,
        ArcProblems: 0.6,
        CycleWithoutCancel: 0.3,
        // Its work grows with the G codes of a line.
        ModalGroupConflict: 0.5,
        AxisWordsConflict: 0.3,
        ZeroRadiusArc: 0.3,
        TooManyMCodes: 0.3,
        ImpliedPoint: 0.3,
        ClampedAxisMoves: 0.3,
    ]
}

/// A boxed rule, so that a budget's rule can be added to a lint.
struct Boxed(Box<dyn Rule>);

impl Rule for Boxed {
    fn codes(&self) -> &'static [&'static str] {
        self.0.codes()
    }

    fn category(&self) -> nclex::lint::Category {
        self.0.category()
    }

    fn line(
        &mut self,
        cx: &mut nclex::lint::Context<'_>,
        line: nclex::program::Line<'_>,
        state: &nclex::state::State,
    ) {
        self.0.line(cx, line, state);
    }

    fn end(
        &mut self,
        cx: &mut nclex::lint::Context<'_>,
        line: nclex::program::Line<'_>,
        state: &nclex::state::State,
    ) {
        self.0.end(cx, line, state);
    }

    fn done(&self) -> bool {
        self.0.done()
    }
}

#[test]
fn every_built_in_rule_has_a_budget() {
    let budgeted: BTreeSet<_> = budgets()
        .iter()
        .flat_map(|budget| (budget.rule)().codes().iter().copied())
        .collect();
    let built_in: BTreeSet<_> = Lint::new().codes().collect();
    assert_eq!(budgeted, built_in);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing needs an optimised build")]
fn each_rule_stays_within_its_budget() {
    let mut over = Vec::new();
    let mut out = std::io::stdout().lock();
    for (program_name, program) in programs() {
        // A rule's share of the walk, measured afresh.
        let share = |budget: &Budget| {
            let walk = walk(&program);
            let empty = run(&program, Lint::empty);
            let alone = run(&program, || Lint::empty().with_rule(Boxed((budget.rule)())));
            (alone - empty) / walk
        };
        for budget in budgets() {
            let mut measured = share(&budget);
            if measured > budget.share {
                measured = measured.min(share(&budget));
            }
            writeln!(out, "{program_name:8} {:24} {measured:+.2}", budget.name).unwrap();
            if measured > budget.share {
                over.push(format!(
                    "{} on {program_name}: {measured:.2} of the walk, budget {}",
                    budget.name, budget.share
                ));
            }
        }
    }
    assert!(over.is_empty(), "{over:#?}");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing needs an optimised build")]
fn lint_takes_at_most_two_and_a_half_times_the_walk() {
    let mut over = Vec::new();
    let mut out = std::io::stdout().lock();
    for (name, program) in programs() {
        let ratio = || run(&program, Lint::new) / walk(&program);
        let mut measured = ratio();
        if measured > BOUND {
            measured = measured.min(ratio());
        }
        writeln!(out, "{name:8} lint {measured:.2} times the walk").unwrap();
        if measured > BOUND {
            over.push(format!("{name}: {measured:.2} times the walk"));
        }
    }
    assert!(over.is_empty(), "{over:#?}");
}
