//! Lexing throughput (goal G6). Run with `cargo bench`; results are recorded in
//! the changelog when performance changes.
#![allow(missing_docs, reason = "criterion's macros generate the entry points")]

use std::fmt::Write as _;
use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use nclex::dialect::Dialect;
use nclex::lex::{LineFacts, LineKind, tokens};
use nclex::number::Decimal;
use nclex::program::Program;
use nclex::query::{Query, motion_mode_lines, tool_changes};
use nclex::stream::Reader;
use nclex::text::lines;

/// A CAM-style milling program: numbered linear moves with three axes and a
/// comment every 50 blocks, coordinates from a fixed pseudo-random sequence.
fn cam_program(blocks: usize) -> String {
    let mut text = String::from("%\r\nO1000 (BENCH)\r\nG90 G54 G17 G21\r\n");
    let mut state: u64 = 6983;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) % 200_000
    };
    for n in 1..=blocks {
        let (x, y, z) = (next(), next(), next() % 20_000);
        // Writing to a `String` cannot fail.
        write!(
            text,
            "N{n} G01 X{}.{:03} Y-{}.{:03} Z{}.{:03}",
            x / 1000,
            x % 1000,
            y / 1000,
            y % 1000,
            z / 1000,
            z % 1000
        )
        .ok();
        if n % 50 == 0 {
            text.push_str(" (PASS)");
        }
        text.push_str("\r\n");
    }
    text.push_str("M30\r\n%\r\n");
    text
}

/// Lexes every line and counts the tokens.
fn lex_program(text: &str, dialect: &Dialect) -> usize {
    lines(text)
        .map(|line| tokens(line.content(), dialect).count())
        .sum()
}

/// Lexes every line once and computes its facts from the same tokens; counts
/// the motion blocks.
fn classify_program(text: &str, dialect: &Dialect) -> usize {
    lines(text)
        .filter(|line| {
            LineFacts::of(tokens(line.content(), dialect), dialect).kind() == LineKind::Motion
        })
        .count()
}

/// Walking the modal state of every line (feature `state`): reading each state in
/// place, and copying it out as the iterator does.
#[cfg(feature = "state")]
fn bench_states(c: &mut Criterion, built: &Program, bytes: u64) {
    let mut group = c.benchmark_group("state");
    group.throughput(Throughput::Bytes(bytes));
    group.bench_function("walk_100k_blocks", |b| {
        b.iter(|| {
            let mut walk = nclex::state::states(black_box(built));
            let mut moves = 0_usize;
            while walk.advance().is_some() {
                moves += usize::from(walk.state().moves());
            }
            moves
        });
    });
    group.bench_function("iterate_100k_blocks", |b| {
        b.iter(|| {
            nclex::state::states(black_box(built))
                .filter(|(_, state)| state.moves())
                .count()
        });
    });
    group.finish();
}

/// A program of arcs: alternating `G2` and `G3`, half with `I J` centres and
/// half with `R`, on a pseudo-random walk.
#[cfg(feature = "state")]
fn arc_program(blocks: usize) -> String {
    let mut text = String::from("G90 G17 G21\r\nG0 X0 Y0 Z0\r\n");
    let mut state: u64 = 6983;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) % 20_000
    };
    for n in 1..=blocks {
        let (x, y) = (next(), next());
        let code = if n % 2 == 0 { 2 } else { 3 };
        let centre = if n % 4 < 2 {
            format!(
                "I{}.{:03} J-{}.{:03}",
                x / 1000,
                x % 1000,
                y / 1000,
                y % 1000
            )
        } else {
            format!("R{}.{:03}", 20 + x / 1000, x % 1000)
        };
        // Writing to a `String` cannot fail.
        write!(
            text,
            "N{n} G{code} X{}.{:03} Y{}.{:03} {centre}\r\n",
            x / 1000,
            x % 1000,
            y / 1000,
            y % 1000
        )
        .ok();
    }
    text
}

/// Path lengths (feature `state`): the straight moves of the CAM program, and a
/// program of arcs.
#[cfg(feature = "state")]
fn bench_paths(c: &mut Criterion, built: &Program, bytes: u64) {
    let mut group = c.benchmark_group("path");
    group.throughput(Throughput::Bytes(bytes));
    group.bench_function("lines_100k_blocks", |b| {
        b.iter(|| nclex::path::path_lengths(black_box(built), 3).total());
    });
    group.finish();
    let text = arc_program(100_000);
    let arcs = Program::new(text.as_str(), Dialect::fanuc_mill())
        .unwrap_or_else(|_| std::process::abort());
    let mut group = c.benchmark_group("path");
    group.throughput(Throughput::Bytes(text.len() as u64));
    group.bench_function("arcs_100k_blocks", |b| {
        b.iter(|| nclex::path::path_lengths(black_box(&arcs), 3).total());
    });
    group.finish();
}

/// Queries over the built program: a literal in most lines, a rare one, a
/// word with a condition, a code on every block, and the navigation passes.
fn bench_queries(c: &mut Criterion, built: &Program, bytes: u64) {
    let mut group = c.benchmark_group("query");
    group.throughput(Throughput::Bytes(bytes));
    let searches = [
        ("text_common_100k_blocks", Query::text("y-1")),
        ("text_rare_100k_blocks", Query::text("pass")),
        (
            "word_range_100k_blocks",
            Decimal::new(5, 0).map_or_else(|| Query::word('Z'), |v| Query::word('Z').min(v)),
        ),
        (
            "code_100k_blocks",
            Query::code("G1").unwrap_or_else(|_| std::process::abort()),
        ),
    ];
    for (name, query) in &searches {
        group.bench_function(*name, |b| {
            b.iter(|| query.find(black_box(built).lines()).count());
        });
    }
    group.bench_function("tool_changes_100k_blocks", |b| {
        b.iter(|| tool_changes(black_box(built).lines(), 'T').count());
    });
    group.bench_function("motion_mode_lines_100k_blocks", |b| {
        b.iter(|| motion_mode_lines(black_box(built).lines()).count());
    });
    group.finish();
}

fn benches(c: &mut Criterion) {
    let dialect = Dialect::fanuc_mill();
    let program = cam_program(100_000);

    let mut group = c.benchmark_group("lex");
    group.throughput(Throughput::Bytes(program.len() as u64));
    group.bench_function("cam_program_100k_blocks", |b| {
        b.iter(|| lex_program(black_box(&program), &dialect));
    });
    group.bench_function("with_facts_100k_blocks", |b| {
        b.iter(|| classify_program(black_box(&program), &dialect));
    });
    group.bench_function("lines_only_100k_blocks", |b| {
        b.iter(|| lines(black_box(&program)).count());
    });
    group.finish();

    let mut group = c.benchmark_group("program");
    group.throughput(Throughput::Bytes(program.len() as u64));
    group.bench_function("build_100k_blocks", |b| {
        b.iter(|| Program::new(black_box(program.as_str()), dialect.clone()));
    });
    let built = Program::new(program.as_str(), dialect.clone()).unwrap_or_else(|_| {
        // The bench program is a few megabytes, far below the 4 GiB limit.
        std::process::abort()
    });
    group.bench_function("read_tokens_100k_blocks", |b| {
        b.iter(|| {
            black_box(&built)
                .lines()
                .map(|line| line.tokens().map(|t| t.text().len()).sum::<usize>())
                .sum::<usize>()
        });
    });
    group.bench_function("read_facts_100k_blocks", |b| {
        b.iter(|| {
            black_box(&built)
                .lines()
                .filter(|line| line.facts().kind() == LineKind::Motion)
                .count()
        });
    });
    group.finish();

    bench_queries(c, &built, program.len() as u64);
    #[cfg(feature = "state")]
    bench_states(c, &built, program.len() as u64);
    #[cfg(feature = "state")]
    bench_paths(c, &built, program.len() as u64);

    let mut group = c.benchmark_group("stream");
    group.throughput(Throughput::Bytes(program.len() as u64));
    group.bench_function("read_facts_100k_blocks", |b| {
        b.iter(|| {
            let mut reader = Reader::new(black_box(program.as_bytes()), dialect.clone());
            let mut motion = 0;
            while let Some(Ok(line)) = reader.next_line() {
                motion += usize::from(line.facts().kind() == LineKind::Motion);
            }
            motion
        });
    });
    group.finish();

    // One block replaced by a longer one and back: the cost of an edit is
    // lexing the block plus moving what follows it.
    let mut group = c.benchmark_group("edit");
    group.throughput(Throughput::Elements(2));
    let mut editable = built.clone();
    for (name, line) in [
        ("first_block_of_100k", 3),
        ("middle_block_of_100k", 50_000),
        ("last_block_of_100k", built.line_count() - 3),
    ] {
        let original = editable
            .line(line)
            .map(|line| line.text().to_owned())
            .unwrap_or_default();
        group.bench_function(name, |b| {
            b.iter(|| {
                let a = editable.replace_lines(line..line + 1, "N1 G00 X0. Y0. Z50.\r\n");
                let b = editable.replace_lines(line..line + 1, &original);
                black_box((a, b))
            });
        });
    }
    group.finish();

    let mut group = c.benchmark_group("number");
    group.throughput(Throughput::Elements(1));
    group.bench_function("parse_decimal", |b| {
        b.iter(|| black_box("-123.4567").parse::<Decimal>());
    });
    group.finish();
}

criterion_group!(lex, benches);
criterion_main!(lex);
