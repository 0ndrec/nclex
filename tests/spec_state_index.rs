//! The state index (state specification, M-3.2 and M-3.3): the state of any
//! line from the nearest snapshot, and snapshots that survive edits above them.
#![cfg(feature = "sim")]

use std::num::NonZeroUsize;

use nclex::dialect::Dialect;
use nclex::program::Program;
use nclex::state::{State, StateIndex, states};
use proptest::prelude::*;

fn walked(program: &Program) -> Vec<State> {
    states(program).map(|(_, state)| state).collect()
}

fn stride(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

/// Lines of words that change the state: motion, distance mode, reference
/// return, axes, tools, feeds, comments, blank lines.
fn programs() -> impl Strategy<Value = String> {
    let word = prop::sample::select(vec![
        "G0", "G1", "G2", "G90", "G91", "G28", "G80", "G81", "G18", "X1", "X-2.5", "Y0.5", "Z#1",
        "T3", "T#2", "F100", "M3", "M5", "M8", "N10", "(c)", "%",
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
fn m_3_3_an_edit_forgets_only_the_snapshots_below_it() {
    let text = "G91 X1\n".repeat(1000);
    let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
    let mut index = StateIndex::with_stride(stride(100));
    index.state_at(&program, 999);
    assert_eq!(index.snapshot_count(), 10);
    let change = program.replace_lines(300..301, "G91 X2\n").unwrap();
    index.update(&change);
    assert_eq!(
        index.snapshot_count(),
        4,
        "before lines 0, 100, 200 and 300"
    );
    let expected = walked(&program);
    assert_eq!(index.state_at(&program, 999).as_ref(), expected.last());
    index.invalidate(0);
    assert_eq!(index.snapshot_count(), 1);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn the_index_agrees_with_a_fresh_walk_after_edits(
        text in programs(),
        n in 1_usize..8,
        edits in prop::collection::vec(edits(), 0..6),
        probes in prop::collection::vec(0.0..=1.0_f64, 1..12),
    ) {
        let mut program = Program::new(text.as_str(), Dialect::fanuc_mill()).unwrap();
        let mut index = StateIndex::with_stride(stride(n));
        for (start, len, new) in edits {
            // Ask first, so that snapshots exist when the edit comes.
            for &probe in &probes {
                let line = scaled(probe, program.line_count());
                index.state_at(&program, line);
            }
            let count = program.line_count();
            let first = scaled(start, count);
            let last = (first + scaled(len, count)).min(count);
            let change = program.replace_lines(first..last, &new).unwrap();
            index.update(&change);
            let expected = walked(&program);
            for &probe in &probes {
                let line = scaled(probe, program.line_count());
                let state = index.state_at(&program, line);
                prop_assert_eq!(state.as_ref(), expected.get(line));
            }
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
