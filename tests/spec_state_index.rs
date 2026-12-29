//! The state index (state specification, M-3.2, M-3.3, M-3.5 and M-3.6): the
//! state of any line from the nearest snapshot, snapshots that survive edits,
//! programs the index notices, and walks that start from a snapshot.
#![cfg(feature = "state")]

use std::num::NonZeroUsize;

use nclex::dialect::Dialect;
use nclex::program::Program;
use nclex::state::{State, StateIndex, states, states_in};
use proptest::prelude::*;

fn walked(program: &Program) -> Vec<State> {
    states(program).map(|(_, state)| state).collect()
}

/// A state as a fresh walk must give it: values and the scale of every decimal.
fn exact(state: Option<&State>) -> String {
    format!("{state:?}")
}

fn stride(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

/// Lines of words that change the state: motion, distance mode, reference
/// return, axes, tools, feeds, speeds and their mode and limit, comments,
/// blank lines.
fn programs() -> impl Strategy<Value = String> {
    let word = prop::sample::select(vec![
        "G0", "G1", "G2", "G90", "G91", "G28", "G80", "G81", "G18", "X1", "X1.0", "X-2.5", "Y0.5",
        "Z#1", "T3", "T#2", "F100", "F100.0", "M3", "M5", "M8", "G96", "G97", "G92", "S500",
        "S500.0", "N10", "(c)", "%", "F#1", "S#2", "G50",
    ]);
    let line = prop::collection::vec(word, 0..4).prop_map(|words| words.join(" "));
    prop::collection::vec(line, 1..60).prop_map(|lines| lines.join("\n"))
}

/// An edit: lines to replace (as fractions of the line count) and their new text.
fn edits() -> impl Strategy<Value = (f64, f64, String)> {
    (
        0.0..=1.0,
        0.0..=0.3,
        programs().prop_map(|text| text.lines().take(5).collect::<Vec<_>>().join("\n")),
    )
}

#[test]
fn m_3_2_the_state_of_every_line() {
    let program =
        Program::new("G0 X1\nG91\nX1\nT4\nX1\n(c)\nG90 X0", Dialect::fanuc_mill()).unwrap();
    let expected = walked(&program);
    for n in [1, 2, 3, 256] {
        let mut index = StateIndex::with_stride(stride(n));
        for (line, state) in expected.iter().enumerate().rev() {
            assert_eq!(
                index.state_at(&program, line).as_ref(),
                Some(state),
                "stride {n}, line {line}"
            );
        }
        assert_eq!(index.state_at(&program, expected.len()), None);
    }
}

#[test]
fn m_3_2_snapshots_are_kept_every_stride_lines() {
    let text = "X1\n".repeat(1000);
    let program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::new();
    assert_eq!(index.stride().get(), 256);
    assert_eq!(index.snapshot_count(), 1, "the state before line 0");
    index.state_at(&program, 600);
    assert_eq!(index.snapshot_count(), 3, "before lines 0, 256 and 512");
    index.state_at(&program, 10);
    assert_eq!(index.snapshot_count(), 3);
    let last = program.line_count() - 1;
    index.state_at(&program, last);
    assert_eq!(index.snapshot_count(), last / 256 + 1);
    assert_eq!(index.snapshot_count(), 4, "and before line 768");
}

#[test]
fn m_3_3_an_edit_keeps_the_snapshots_above_it_and_moves_those_below() {
    let text = "G91 X1\n".repeat(1000);
    let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::with_stride(stride(100));
    index.state_at(&program, 999);
    assert_eq!(index.snapshot_count(), 10);
    let change = program.replace_lines(300..301, "G91 X2\n").unwrap();
    index.update(&change);
    assert_eq!(
        index.snapshot_count(),
        10,
        "kept before lines 0 to 300, moved by 0 after"
    );
    let expected = walked(&program);
    assert_eq!(index.state_at(&program, 999).as_ref(), expected.last());
    assert_eq!(index.snapshot_count(), 10);
    index.invalidate(0);
    assert_eq!(index.snapshot_count(), 1);
}

#[test]
fn m_3_3_snapshots_inside_the_replaced_lines_are_forgotten() {
    let text = "G1 X1\n".repeat(1000);
    let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::with_stride(stride(100));
    index.state_at(&program, 999);
    // Lines 50..350 go: the snapshots before lines 100, 200 and 300 with them,
    // and those before lines 400 to 900 move up by 300.
    let change = program.replace_lines(50..350, "").unwrap();
    index.update(&change);
    assert_eq!(index.snapshot_count(), 7);
    let expected = walked(&program);
    for line in (0..program.line_count()).rev() {
        assert_eq!(
            exact(index.state_at(&program, line).as_ref()),
            exact(expected.get(line))
        );
    }
}

#[test]
fn m_3_2_a_walk_fills_the_gap_an_insertion_leaves() {
    let text = "G1 X1\n".repeat(1000);
    let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::with_stride(stride(100));
    index.state_at(&program, 999);
    let change = program
        .replace_lines(50..50, &"G1 X2\n".repeat(300))
        .unwrap();
    index.update(&change);
    assert_eq!(
        index.snapshot_count(),
        10,
        "those before lines 100 to 900 move to 400 to 1200"
    );
    let last = program.line_count() - 1;
    assert_eq!(
        exact(index.state_at(&program, last).as_ref()),
        exact(walked(&program).last())
    );
    assert_eq!(
        index.snapshot_count(),
        13,
        "and the walk takes them before lines 100, 200, 300"
    );
}

#[test]
fn m_3_3_an_edit_whose_effect_ends_gives_the_states_of_a_fresh_walk() {
    // The feed of line 10 changes, and line 11 sets it again.
    let text = "G1 X1 F100\n".repeat(1000);
    let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::with_stride(stride(100));
    index.state_at(&program, 999);
    let change = program.replace_lines(10..11, "G1 X1 F100.0\n").unwrap();
    index.update(&change);
    let expected = walked(&program);
    for line in [999, 10, 11, 150, 0] {
        assert_eq!(
            exact(index.state_at(&program, line).as_ref()),
            exact(expected.get(line)),
            "line {line}"
        );
    }
}

#[test]
fn m_3_3_an_edit_of_the_speed_mode_or_limit_reaches_every_later_line() {
    // Lines that differ only in the speed mode, or only in the speed limit,
    // are other states.
    for (text, edit) in [("G96\n", "G97\n"), ("G92 S3000\n", "G92 S2000\n")] {
        let text = format!("{text}{}", "G1 X1\n".repeat(20));
        let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
        let mut index = StateIndex::with_stride(stride(2));
        index.state_at(&program, 20);
        let change = program.replace_lines(0..1, edit).unwrap();
        index.update(&change);
        let expected = walked(&program);
        for line in [20, 1, 10] {
            assert_eq!(
                exact(index.state_at(&program, line).as_ref()),
                exact(expected.get(line)),
                "{edit:?}, line {line}"
            );
        }
    }
}

#[test]
fn m_3_3_the_same_value_at_another_scale_is_another_state() {
    // F100 becomes F100.0: the states are equal by value, and a fresh walk
    // prints the feed as 100.0 on every later line.
    let text = format!("F100\n{}", "G1 X1\n".repeat(20));
    let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::with_stride(stride(2));
    index.state_at(&program, 20);
    let change = program.replace_lines(0..1, "F100.0\n").unwrap();
    index.update(&change);
    let feed = index.state_at(&program, 20).and_then(|state| state.feed());
    assert_eq!(feed.map(|f| f.to_string()).as_deref(), Some("100.0"));
    assert_eq!(
        exact(index.state_at(&program, 20).as_ref()),
        exact(walked(&program).last())
    );
}

#[test]
fn m_3_5_an_index_notices_another_program() {
    let text = "T1\n".repeat(1000);
    let program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let other = Program::new("T2\n".repeat(1000), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::with_stride(stride(100));
    index.state_at(&program, 999);
    assert_eq!(index.snapshot_count(), 10);
    // A clone has the same stamp: the snapshots stay.
    assert_eq!(
        index.state_at(&program.clone(), 999).and_then(|s| s.tool()),
        Some(1)
    );
    assert_eq!(index.snapshot_count(), 10);
    // Another program does not: they are forgotten.
    assert_eq!(index.state_at(&other, 500).and_then(|s| s.tool()), Some(2));
    assert_eq!(index.snapshot_count(), 6);
    assert_eq!(
        index.state_at(&program, 500).and_then(|s| s.tool()),
        Some(1)
    );
    // Even with the same text and dialect, another program has its own stamp.
    let same = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    assert_eq!(index.state_at(&same, 0).and_then(|s| s.tool()), Some(1));
    assert_eq!(index.snapshot_count(), 1);
}

#[test]
fn m_3_5_an_index_notices_an_edit_it_was_not_told_about() {
    let mut program = Program::new("T1\n".repeat(1000), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::with_stride(stride(100));
    index.state_at(&program, 999);
    program.replace_lines(0..1, "T7\n").unwrap();
    assert_eq!(
        index.state_at(&program, 999).and_then(|s| s.tool()),
        Some(1)
    );
    assert_eq!(index.state_at(&program, 0).and_then(|s| s.tool()), Some(7));
    // A program edited back to its old text has a new stamp all the same.
    program.replace_lines(0..1, "T1\n").unwrap();
    assert_eq!(index.state_at(&program, 0).and_then(|s| s.tool()), Some(1));
    assert_eq!(index.snapshot_count(), 1);
}

#[test]
fn m_3_5_an_index_refuses_changes_that_do_not_follow() {
    let fresh = |program: &Program, line: usize| exact(walked(program).get(line));
    let text = "G91 X1\n".repeat(500);
    let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let mut other = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::with_stride(stride(50));
    index.state_at(&program, 499);

    // A change of another program.
    let foreign = other.replace_lines(0..1, "G91 X5\n").unwrap();
    index.update(&foreign);
    assert_eq!(
        exact(index.state_at(&program, 499).as_ref()),
        fresh(&program, 499)
    );

    // A change given twice.
    let change = program.replace_lines(100..101, "G91 X3\n").unwrap();
    index.update(&change);
    index.update(&change);
    assert_eq!(
        exact(index.state_at(&program, 499).as_ref()),
        fresh(&program, 499)
    );

    // A change after an edit the index was not told about.
    program.replace_lines(200..201, "G91 X4\n").unwrap();
    let change = program.replace_lines(300..301, "G90 X0\n").unwrap();
    index.update(&change);
    assert_eq!(
        exact(index.state_at(&program, 250).as_ref()),
        fresh(&program, 250)
    );
    assert_eq!(
        exact(index.state_at(&program, 499).as_ref()),
        fresh(&program, 499)
    );

    // A change given to an index that holds nothing yet.
    let mut empty = StateIndex::new();
    let change = program.replace_lines(0..1, "G91 X9\n").unwrap();
    empty.update(&change);
    assert_eq!(
        exact(empty.state_at(&program, 499).as_ref()),
        fresh(&program, 499)
    );
}

#[test]
fn m_3_6_a_walk_from_the_index_is_that_of_states_in() {
    let text = "G0 X1\nG91\nX1\nT4 F100.0\nX1.0\n(c)\nG90 X0\n".repeat(40);
    let program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let count = program.line_count();
    let mut index = StateIndex::with_stride(stride(16));
    for range in [
        0..0,
        0..5,
        3..9,
        100..120,
        count - 1..count,
        count..count + 3,
        7..count + 9,
        // A reversed range, clamped to no lines (M-3.1).
        core::ops::Range { start: 50, end: 20 },
    ] {
        let expected = states_in(&program, range.clone());
        let mut walk = index.states_in(&program, range.clone());
        assert_eq!(
            exact(Some(walk.state())),
            exact(Some(expected.state())),
            "{range:?}"
        );
        let found: Vec<_> = walk
            .by_ref()
            .map(|(line, state)| (line.index(), exact(Some(&state))))
            .collect();
        let wanted: Vec<_> = expected
            .map(|(line, state)| (line.index(), exact(Some(&state))))
            .collect();
        assert_eq!(found, wanted, "{range:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Whatever edits come, told to the index or not, it gives the states of a
    /// fresh walk, scales included (M-3.3, M-3.5), and walks from it are those
    /// of `states_in` (M-3.6).
    #[test]
    fn the_index_agrees_with_a_fresh_walk_after_edits(
        text in programs(),
        n in 1_usize..8,
        edits in prop::collection::vec((edits(), prop::bool::weighted(0.9)), 0..6),
        probes in prop::collection::vec(0.0..=1.0_f64, 1..12),
    ) {
        let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
        let mut index = StateIndex::with_stride(stride(n));
        for ((start, len, new), told) in edits {
            // Ask first, so that snapshots exist when the edit comes.
            for &probe in &probes {
                let line = scaled(probe, program.line_count());
                index.state_at(&program, line);
            }
            let count = program.line_count();
            let first = scaled(start, count);
            let last = (first + scaled(len, count)).min(count);
            let change = program.replace_lines(first..last, &new).unwrap();
            if told {
                index.update(&change);
            }
            let expected = walked(&program);
            for &probe in &probes {
                let line = scaled(probe, program.line_count());
                let state = index.state_at(&program, line);
                prop_assert_eq!(exact(state.as_ref()), exact(expected.get(line)));
            }
            let from = scaled(start, program.line_count());
            let walk: Vec<_> = index
                .states_in(&program, from..from + 7)
                .map(|(line, state)| (line.index(), exact(Some(&state))))
                .collect();
            let fresh: Vec<_> = states_in(&program, from..from + 7)
                .map(|(line, state)| (line.index(), exact(Some(&state))))
                .collect();
            prop_assert_eq!(walk, fresh);
        }
    }
}

/// `fraction` of `count`, as a line index below `count`.
fn scaled(fraction: f64, count: usize) -> usize {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let line = (fraction * count as f64) as usize;
    line.min(count.saturating_sub(1))
}
