//! Goal G4: no G or M code is read by its number (dialect specification,
//! D-1.4). Each built-in dialect is renumbered, every code `n` becoming
//! `n + 500`, and so are the programs of the corpus and of the differential
//! test: the line kinds, states, queries and lint findings must not change.
//! The initial plane and units are the dialect's (M-2.2), not those of a code.
#![cfg(all(feature = "lint", feature = "serde"))]

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use nclex::dialect::{Code, Dialect, WordRole};
use nclex::lex::{TokenKind, Value, tokens};
use nclex::lint::lint;
use nclex::modal::{Effect, Motion, Units};
use nclex::number::Decimal;
use nclex::program::Program;
use nclex::query::{motion_mode_lines, tool_changes};
use nclex::state::{State, states};
use nclex::text::lines;
use serde_json::Value as Json;

/// How far every code moves.
const SHIFT: u16 = 500;

fn shift() -> Decimal {
    Decimal::new(i64::from(SHIFT), 0).unwrap()
}

/// An effect of a moved code: a cycle keeps its code, which moves too.
fn moved(effect: Effect) -> Effect {
    match effect {
        Effect::Motion(Motion::Cycle(code)) => Effect::Motion(Motion::Cycle(code + SHIFT)),
        other => other,
    }
}

/// `dialect` under another name, with every code `n` moved to `n + 500`.
fn renumbered(dialect: &Dialect) -> Dialect {
    let mut ours = Dialect::new("renumbered")
        .unwrap()
        .with_paren_comments(dialect.paren_comments())
        .with_semicolon_comments(dialect.semicolon_comments())
        .with_skip_mark(dialect.skip_mark())
        .and_then(|d| d.with_program_delimiters(dialect.program_delimiters()))
        .and_then(|d| d.with_block_address(dialect.block_address()))
        .and_then(|d| d.with_axes(dialect.axes()))
        .unwrap()
        .with_absolute_arc_centres(dialect.absolute_arc_centres());
    for &role in WordRole::ALL {
        ours = ours.with_address(role, dialect.address(role)).unwrap();
    }
    let base: Vec<_> = ours.codes().map(|(a, c, _)| (a, c)).collect();
    for (address, code) in base {
        ours = ours.without_code(address, code).unwrap();
    }
    for (address, code, entry) in dialect.codes() {
        let mut entry_moved = Code::new();
        for effect in entry.effects() {
            entry_moved = entry_moved.with_effect(moved(effect)).unwrap();
        }
        if let Some(description) = entry.description() {
            entry_moved = entry_moved
                .with_description(description.to_owned())
                .unwrap();
        }
        let code = code.checked_add(shift()).unwrap();
        ours = ours.with_code(address, code, entry_moved).unwrap();
    }
    for address in ['G', 'M'] {
        ours = ours
            .with_complete_table(address, dialect.has_complete_table(address))
            .unwrap();
    }
    for units in [Units::Millimetre, Units::Inch] {
        ours = ours
            .with_arc_tolerance(units, dialect.arc_tolerance(units))
            .and_then(|d| d.with_radius_tolerance(units, dialect.radius_tolerance(units)))
            .unwrap();
    }
    ours.with_default_units(dialect.default_units())
        .with_default_plane(dialect.default_plane())
        .with_default_feed_mode(dialect.default_feed_mode())
        .with_max_m_codes(dialect.max_m_codes())
        .with_incremental_addresses(dialect.incremental_addresses())
        .unwrap()
}

/// `source` with the value `v` of every `G` and `M` word written `v + 500`;
/// all else as it was.
fn renumbered_program(source: &str, dialect: &Dialect) -> String {
    let mut out = String::with_capacity(source.len() + source.len() / 4);
    for line in lines(source) {
        for token in tokens(line.content(), dialect) {
            let moved = match token.kind() {
                TokenKind::Word {
                    address: 'G' | 'M',
                    value: Value::Number(number),
                } => number.checked_add(shift()),
                _ => None,
            };
            match moved {
                Some(number) => {
                    out.extend(token.text().chars().next());
                    write!(out, "{number}").unwrap();
                }
                None => out.push_str(token.text()),
            }
        }
        out.push_str(line.terminator());
    }
    out
}

/// A state, with a cycle's code moved back by `back`.
fn view(state: &State, dialect: &Dialect, back: u16) -> String {
    let motion = match state.motion() {
        Some(Motion::Cycle(code)) => Some(Motion::Cycle(code - back)),
        other => other,
    };
    let mut out = format!(
        "{motion:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {}",
        state.plane(),
        state.distance(),
        state.compensation(),
        state.length_compensation(),
        state.units(),
        state.feed_mode(),
        state.tool(),
        state.radius_offset(),
        state.length_offset(),
        state.feed(),
        state.speed(),
        state.spindle(),
        state.coolant(),
        state.moves(),
    );
    for axis in dialect.axes() {
        write!(
            out,
            " {axis}{:?}>{:?}",
            state.start(axis),
            state.position(axis)
        )
        .unwrap();
    }
    out
}

/// What the program means, with cycle codes moved back by `back`: line
/// kinds, states, motion-mode lines, tool changes and lint's findings
/// without their messages, which name the codes.
fn meaning(program: &Program, back: u16) -> Vec<String> {
    let dialect = program.dialect();
    let mut out: Vec<String> = program
        .lines()
        .map(|line| format!("{:?}", line.facts().kind()))
        .collect();
    out.extend(
        states(program)
            .map(|(line, state)| format!("{} {}", line.index(), view(&state, dialect, back))),
    );
    out.extend(motion_mode_lines(program.lines()).map(|line| format!("mode {}", line.index())));
    out.extend(
        (dialect.address(WordRole::Tool).into_iter())
            .flat_map(|tool| tool_changes(program.lines(), tool))
            .map(|change| format!("tool {} {:?}", change.line().index(), change.tool())),
    );
    out.extend(lint(program).diagnostics().iter().map(|d| {
        format!(
            "{:?} {} {} {}",
            d.line(),
            d.severity(),
            d.code(),
            d.category()
        )
    }));
    out
}

/// Checks `source` under `dialect` against its renumbered form; gives the
/// codes lint found.
fn check(source: &str, dialect: &Dialect, ours: &Dialect) -> Vec<&'static str> {
    let program = Program::new(source, dialect.clone()).unwrap();
    let text = renumbered_program(source, dialect);
    let moved = Program::new(text.as_str(), ours.clone()).unwrap();
    let expected = meaning(&program, 0);
    let actual = meaning(&moved, SHIFT);
    if let Some(i) =
        (0..expected.len().max(actual.len())).find(|&i| expected.get(i) != actual.get(i))
    {
        panic!(
            "{}: renumbered, the program means something else at {:?} / {:?}\n--- program\n{source}\n--- renumbered\n{text}",
            dialect.name(),
            expected.get(i),
            actual.get(i),
        );
    }
    lint(&program)
        .diagnostics()
        .iter()
        .map(nclex::lint::Diagnostic::code)
        .collect()
}

/// Programs that give every rule that knows codes by their effects
/// something to find.
const PROGRAMS: [&str; 4] = [
    "G41 X1\nG43 Z1\nG1 X2 F100\nS1000\nT1\nG0 X3\nG81 X1 Z-1 R1 F1\nX2\n",
    "%\nO1\nT1 M6\nG43 H1 Z5\nS1000 M3\nG1 X1 F100\nG2 X2 Y1 R1\nG28 G91 Z0\nG90\nM30\n%\n",
    "G17 G90 G94 G21 G40 G49 G80 G54 G98 G0 M8 M9 G42 X1\nG44 Z1\nG3 X1 Y1 I1\nM2\n",
    "G0 G1 X1\nG01 G28 X2\nM3 M5 M4\nG91\nG73 X1 Z-1 R1 Q1 F1\n",
];

#[test]
fn renumbered_dialects_and_programs_mean_the_same() {
    let mut programs: Vec<(String, String)> = Vec::new();
    for name in Dialect::BUILT_IN {
        for program in PROGRAMS {
            programs.push((name.to_owned(), program.to_owned()));
        }
    }
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    for entry in fs::read_dir(corpus).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "nc") {
            let text = String::from_utf8(fs::read(&path).unwrap()).unwrap();
            for name in Dialect::BUILT_IN {
                programs.push((name.to_owned(), text.clone()));
            }
        }
    }
    let lints = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/differential/lints.jsonl");
    for line in fs::read_to_string(lints).unwrap().lines() {
        let json: Json = serde_json::from_str(line).unwrap();
        programs.push((
            json["dialect"].as_str().unwrap().to_owned(),
            json["text"].as_str().unwrap().to_owned(),
        ));
    }
    assert!(programs.len() > 600, "{} programs", programs.len());

    let mut found = std::collections::BTreeSet::new();
    for name in Dialect::BUILT_IN {
        let dialect = Dialect::built_in(name).unwrap();
        let ours = renumbered(&dialect);
        for (_, source) in programs.iter().filter(|(of, _)| of == name) {
            found.extend(check(source, &dialect, &ours));
        }
    }
    // The rules that know codes by their effects all found something.
    for code in [
        "comp-without-offset",
        "length-comp-without-offset",
        "cutting-without-spindle",
        "speed-without-spindle",
        "incremental-not-restored",
        "tool-not-changed",
        "missing-program-end",
        "cycle-without-cancel",
        "modal-group-conflict",
        "axis-words-conflict",
        "unknown-code",
    ] {
        assert!(found.contains(code), "no program gave {code}");
    }
}

#[test]
fn renumbered_messages_name_the_moved_codes() {
    let dialect = renumbered(&Dialect::fanuc_mill());
    let program = Program::new("T1\nG0 X1\nG543 Z1\nS100\nG581 X1 Z-1 R1 F1\n", dialect).unwrap();
    let messages: Vec<_> = lint(&program)
        .diagnostics()
        .iter()
        .filter(|d| {
            [
                "tool-not-changed",
                "length-comp-without-offset",
                "speed-without-spindle",
                "missing-program-end",
                "cycle-without-cancel",
            ]
            .contains(&d.code())
        })
        .map(|d| d.message().to_owned())
        .collect();
    assert_eq!(
        messages,
        [
            "no M502 or M530 in the program",
            "T word without M506 before the next motion",
            "G543/G544 without an H word",
            "S word without M503/M504 on the block",
            "canned cycle G581 is never cancelled by G580",
        ]
    );
}
