//! The state walk and the path geometry never panic, whatever the text
//! (feature `state`). Every way to reach a line's state gives the same state
//! (M-3.1–M-3.2); every motion line is measured once, to the asked number of
//! decimals, and the sums agree with the measures (M-4.1, M-4.9). Statistics
//! count every line once, and every G and M word once, used or left out;
//! motion statistics hold every known position in the extent of its axis, at
//! its ends, have the path's lengths, and count every motion line once in its
//! units (T-1 to T-3).
//!
//! Input: a dialect byte, a digits byte, a stride byte, then the source. Text
//! that is not UTF-8 is decoded lossily.
#![no_main]

use std::num::NonZeroUsize;

use libfuzzer_sys::fuzz_target;
use nclex::dialect::Dialect;
use nclex::lex::TokenKind;
use nclex::modal::{FeedMode, Units};
use nclex::path::{PathLengths, measure, path_lengths, segments};
use nclex::program::Program;
use nclex::state::{StateIndex, states, states_in};
use nclex::stats::{motion_statistics, statistics};

fuzz_target!(|data: &[u8]| {
    let [dialect, digits, stride, source @ ..] = data else {
        return;
    };
    let dialect = match dialect % 5 {
        0 => Dialect::fanuc_mill(),
        1 => Dialect::fanuc_turn(),
        2 => Dialect::haas_mill(),
        3 => Dialect::siemens_iso(),
        _ => Dialect::generic_iso(),
    };
    let digits = digits % 20;
    let stride = NonZeroUsize::new(usize::from(stride % 8) + 1).unwrap();
    let source = String::from_utf8_lossy(source).into_owned();
    let program = Program::new(source, dialect.clone()).unwrap();

    // The walk, the iterator, a walk from the middle and the index agree.
    let walked: Vec<_> = states(&program).collect();
    assert_eq!(walked.len(), program.line_count());
    let mut walk = states(&program);
    let mut index = StateIndex::with_stride(stride);
    for (line, state) in &walked {
        assert_eq!(walk.advance().map(|l| l.index()), Some(line.index()));
        assert_eq!(walk.state(), state);
        assert_eq!(index.state_at(&program, line.index()).as_ref(), Some(state));
    }
    assert!(walk.advance().is_none());
    let middle = program.line_count() / 2;
    let tail = states_in(&program, middle..program.line_count());
    assert!(tail.map(|(line, state)| (line.index(), state)).eq(walked
        .iter()
        .skip(middle)
        .map(|(line, state)| (line.index(), state.clone()))));

    // Every motion line is measured once, as `measure` measures it alone.
    let scale = digits.min(18);
    let mut expected = PathLengths::new(digits);
    let mut motions = walked
        .iter()
        .filter_map(|(line, state)| Some((line.index(), measure(*line, state, &dialect, digits)?)));
    let mut count = 0;
    for (line, measured) in segments(&program, digits) {
        assert_eq!(motions.next(), Some((line.index(), measured)));
        count += 1;
        if let Some(length) = measured.length() {
            assert_eq!(length.scale(), scale);
            assert!(length.mantissa() >= 0);
        }
        expected.add(measured);
    }
    assert!(motions.next().is_none());

    // The sums are those of the measures, and split by kind.
    let lengths = path_lengths(&program, digits);
    assert_eq!(lengths, expected);
    assert_eq!(lengths.measured() + lengths.unmeasured(), count);
    assert_eq!(lengths.linear().checked_add(lengths.arc()), Some(lengths.cutting()));
    assert_eq!(lengths.rapid().checked_add(lengths.cutting()), Some(lengths.total()));

    // Statistics count every line once, by kind and by terminator.
    let stats = statistics(program.lines());
    assert_eq!(stats.lines(), program.line_count());
    let ends: usize = ["\n", "\r\n", "\r", ""]
        .iter()
        .map(|end| stats.lines_ending_with(end))
        .sum();
    assert_eq!(ends, program.line_count());
    assert!(stats.lines_ending_with("") <= 1);
    if let Some(feeds) = stats.feeds() {
        assert!(feeds.start() <= feeds.end());
    }
    let codes = program
        .lines()
        .flat_map(|line| line.tokens())
        .filter(|token| matches!(token.kind(), TokenKind::Word { address: 'G' | 'M', .. }))
        .count();
    assert_eq!(stats.codes().values().sum::<usize>() + stats.codes_left_out(), codes);

    // Every known position lies in its axis's extent, and some position is
    // at each end of it.
    let motion = motion_statistics(&program, digits);
    assert_eq!(motion.path(), lengths);
    let moves = motion.moves_in(Units::Millimetre) + motion.moves_in(Units::Inch);
    assert_eq!(moves, count);
    let fed = motion.feed_moves_in(FeedMode::PerMinute)
        + motion.feed_moves_in(FeedMode::PerRevolution);
    assert!(fed <= moves);
    for axis in dialect.axes() {
        let positions = walked.iter().filter_map(|(_, state)| state.position(axis));
        match motion.extent(axis) {
            None => assert_eq!(positions.count(), 0),
            Some(extent) => {
                let (mut least, mut greatest) = (false, false);
                for at in positions {
                    assert!(extent.contains(&at));
                    least |= at == *extent.start();
                    greatest |= at == *extent.end();
                }
                assert!(least && greatest);
            }
        }
    }
});
