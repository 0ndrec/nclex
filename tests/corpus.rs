//! Snapshots of the tokens of every program in `corpus/`.
//!
//! Each program `corpus/NAME.nc` has its expected token dump in
//! `tests/snapshots/NAME.tokens`. To accept new or changed dumps, run the test
//! with `NCLEX_BLESS=1` and review the diff like code; see docs/testing.md.

mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use common::show;
use nclex::dialect::Dialect;
use nclex::lex::tokens;
use nclex::text::lines;

/// One row per line: number, terminator, tokens, and `!code` after a token
/// with a diagnostic.
fn dump(source: &str, dialect: &Dialect) -> String {
    let mut out = String::new();
    let mut rebuilt = String::new();
    for (index, line) in lines(source).enumerate() {
        let terminator = match line.terminator() {
            "\r\n" => "CRLF",
            "\n" => "LF",
            "\r" => "CR",
            _ => "--",
        };
        write!(out, "{:>3} {terminator:<4}|", index + 1).unwrap();
        for token in tokens(line.content(), dialect) {
            write!(out, " {}", show(&token)).unwrap();
            if let Some(diagnostic) = token.diagnostic() {
                write!(out, "!{}", diagnostic.code()).unwrap();
            }
            rebuilt.push_str(token.text());
        }
        rebuilt.push_str(line.terminator());
        out.push('\n');
    }
    assert_eq!(rebuilt, source, "the corpus program must round-trip (G1)");
    out
}

#[test]
fn corpus_programs_lex_as_reviewed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let mut programs: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "nc"))
        .collect();
    programs.sort();
    assert!(
        programs.len() >= 6,
        "corpus programs missing from {}",
        dir.display()
    );
    let dialect = Dialect::fanuc_mill();
    let bless = std::env::var_os("NCLEX_BLESS").is_some();
    let mut stale = Vec::new();
    for path in programs {
        let source = String::from_utf8(fs::read(&path).unwrap()).unwrap();
        let actual = dump(&source, &dialect);
        let snapshot = snapshot_path(&path);
        if bless {
            fs::write(&snapshot, &actual).unwrap();
        } else if fs::read_to_string(&snapshot).ok().as_deref() != Some(actual.as_str()) {
            stale.push(first_difference(&snapshot, &actual));
        }
    }
    assert!(
        stale.is_empty(),
        "snapshots differ (rerun with NCLEX_BLESS=1 to accept):\n{}",
        stale.join("\n")
    );
}

fn snapshot_path(program: &Path) -> PathBuf {
    let name = program.file_stem().unwrap().to_str().unwrap();
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(format!("{name}.tokens"))
}

/// The snapshot's name and its first line that differs from `actual`.
fn first_difference(snapshot: &Path, actual: &str) -> String {
    let expected = fs::read_to_string(snapshot).unwrap_or_default();
    let line = expected
        .lines()
        .zip(actual.lines())
        .position(|(e, a)| e != a)
        .unwrap_or_else(|| expected.lines().count().min(actual.lines().count()));
    format!(
        "{}: line {}\n  expected: {}\n  actual:   {}",
        snapshot.display(),
        line + 1,
        expected.lines().nth(line).unwrap_or("<end>"),
        actual.lines().nth(line).unwrap_or("<end>"),
    )
}
