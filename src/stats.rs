//! Statistics of a program in one pass, as plain values: lines by kind and by
//! terminator, the codes used, the tools, the range of feeds and speeds, and
//! the words these leave out; with the modal state (feature `state`), the extent
//! of each axis, the path lengths, and the motion lines in each of the units
//! and feed modes.
//!
//! [`Statistics`] and `MotionStatistics` can also be gathered line by line,
//! so that one walk of a program gives both. The behaviour is defined by the
//! [statistics specification].
//!
//! ```
//! use nclex::dialect::Dialect;
//! use nclex::lex::LineKind;
//! use nclex::program::Program;
//! use nclex::stats::statistics;
//!
//! let program = Program::new("T1 M6\nG0 X0 S900 M3\nG1 X10 F150\nG1 X20 F300\nM30\n", Dialect::fanuc_mill())?;
//! let stats = statistics(program.lines());
//! assert_eq!((stats.lines(), stats.lines_of_kind(LineKind::Motion)), (5, 3));
//! assert_eq!(stats.tools(), [1]);
//! let feeds = stats.feeds().unwrap();
//! assert_eq!((feeds.start().to_string(), feeds.end().to_string()), ("150".into(), "300".into()));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [statistics specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/stats.md

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::ops::RangeInclusive;

use crate::dialect::WordRole;
use crate::lex::{LineKind, Value};
use crate::modal::Effect;
use crate::number::Decimal;
use crate::program::{Line, Lines};

/// The terminators a line can have (L-1.1), in the order of the counts.
const TERMINATORS: [&str; 4] = ["\n", "\r\n", "\r", ""];

/// Statistics of some lines: lines by kind and by terminator, the codes used,
/// the tools, the range of feeds and speeds, and the words these leave out
/// (T-1, T-2).
///
/// Created by [`statistics`], or by [`new`](Self::new) and
/// [`add`](Self::add).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::stats::statistics;
///
/// let program = Program::new("G0 X1\r\nG1 X2 F100\r\nM30", Dialect::fanuc_mill())?;
/// let stats = statistics(program.lines());
/// assert_eq!((stats.lines_ending_with("\r\n"), stats.lines_ending_with("")), (2, 1));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Statistics {
    /// Lines by kind, in the order of `kind_slot`.
    kinds: [usize; 7],
    /// Lines by terminator, in the order of `TERMINATORS`.
    terminators: [usize; 4],
    codes: BTreeMap<(char, Decimal), usize>,
    /// In the order of their first word.
    tools: Vec<i64>,
    /// The tools of `tools`, to find one in O(log n).
    named: BTreeSet<i64>,
    feeds: Option<(Decimal, Decimal)>,
    speeds: Option<(Decimal, Decimal)>,
    /// The words that `codes`, `tools`, `feeds` and `speeds` leave out.
    codes_left_out: usize,
    tools_left_out: usize,
    feeds_left_out: usize,
    speeds_left_out: usize,
}

impl Statistics {
    /// The statistics of no lines: zero and empty.
    ///
    /// ```
    /// use nclex::stats::Statistics;
    ///
    /// let stats = Statistics::new();
    /// assert_eq!(stats.lines(), 0);
    /// assert!(stats.codes().is_empty() && stats.feeds().is_none());
    /// ```
    #[must_use]
    pub const fn new() -> Self {
        Self {
            kinds: [0; 7],
            terminators: [0; 4],
            codes: BTreeMap::new(),
            tools: Vec::new(),
            named: BTreeSet::new(),
            feeds: None,
            speeds: None,
            codes_left_out: 0,
            tools_left_out: 0,
            feeds_left_out: 0,
            speeds_left_out: 0,
        }
    }

    /// Adds a line, reading its tokens once (T-1.1).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::{Statistics, statistics};
    ///
    /// let program = Program::new("T1 M6\nG0 X1 S500\nT2 M6\n", Dialect::fanuc_mill())?;
    /// let mut stats = Statistics::new();
    /// for line in program.lines() {
    ///     stats.add(line);
    /// }
    /// assert_eq!(stats, statistics(program.lines()));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn add(&mut self, line: Line<'_>) {
        if let Some(count) = self.kinds.get_mut(kind_slot(line.kind())) {
            *count += 1;
        }
        let terminator = TERMINATORS.iter().position(|&end| end == line.terminator());
        if let Some(count) = terminator.and_then(|at| self.terminators.get_mut(at)) {
            *count += 1;
        }
        let dialect = line.dialect();
        let tool = dialect.address(WordRole::Tool);
        let feed = dialect.address(WordRole::Feed);
        let speed = dialect.address(WordRole::Speed);
        let divisor = dialect
            .tool_offset_digits()
            .map(|digits| 10_i64.pow(u32::from(digits)));
        // The line's speed words, kept until it is known whether a code of
        // the line makes them a limit (T-2.3).
        let (mut speeds, mut speeds_left_out, mut limit) = (None, 0, false);
        let mut words = line.tokens();
        while let Some((address, value)) = words.next_word_value() {
            let number = match value {
                Value::Number(number) => Some(number),
                Value::Expression(_) | Value::OutOfRange(_) => None,
            };
            if matches!(address, 'G' | 'M') {
                match number {
                    Some(number) => {
                        let code = (address, number.without_trailing_zeros());
                        *self.codes.entry(code).or_insert(0) += 1;
                        limit |= number
                            .to_i64()
                            .and_then(|code| u16::try_from(code).ok())
                            .is_some_and(|code| {
                                dialect.effects(address, code).contains(Effect::SpeedLimit)
                            });
                    }
                    None => self.codes_left_out += 1,
                }
            }
            if Some(address) == tool {
                let value = number.and_then(Decimal::to_i64);
                let value = match divisor {
                    // The value without its offset digits (T-2.2).
                    Some(divisor) => value
                        .filter(|&value| value >= 0)
                        .map(|value| value / divisor),
                    None => value,
                };
                match value {
                    Some(tool) => {
                        if self.named.insert(tool) {
                            self.tools.push(tool);
                        }
                    }
                    None => self.tools_left_out += 1,
                }
            }
            if Some(address) == feed {
                match number {
                    Some(number) => widen(&mut self.feeds, number),
                    None => self.feeds_left_out += 1,
                }
            }
            if Some(address) == speed {
                match number {
                    Some(number) => widen(&mut speeds, number),
                    None => speeds_left_out += 1,
                }
            }
        }
        if !limit {
            if let Some((least, greatest)) = speeds {
                widen(&mut self.speeds, least);
                widen(&mut self.speeds, greatest);
            }
            self.speeds_left_out += speeds_left_out;
        }
    }

    /// The number of lines.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("G0 X1\nG0 X2\nM30\n", Dialect::fanuc_mill())?;
    /// assert_eq!(statistics(program.lines_in(1..9)).lines(), 2);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn lines(&self) -> usize {
        self.kinds.iter().sum()
    }

    /// The number of lines of `kind` (T-1.2).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::LineKind;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("%\nO10\n(PART)\nG0 X1\nM30\n%\n", Dialect::fanuc_mill())?;
    /// let stats = statistics(program.lines());
    /// assert_eq!(stats.lines_of_kind(LineKind::Header), 3);
    /// assert_eq!(stats.lines_of_kind(LineKind::Comment), 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn lines_of_kind(&self, kind: LineKind) -> usize {
        self.kinds.get(kind_slot(kind)).copied().unwrap_or_default()
    }

    /// The number of lines whose terminator is `terminator`: `"\n"`,
    /// `"\r\n"`, `"\r"`, or `""` for a line without one (T-1.3). Any other
    /// text gives 0.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("G0 X1\nG0 X2\r\nM30\n", Dialect::fanuc_mill())?;
    /// let stats = statistics(program.lines());
    /// // Mixed terminators.
    /// assert_eq!((stats.lines_ending_with("\n"), stats.lines_ending_with("\r\n")), (2, 1));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn lines_ending_with(&self, terminator: &str) -> usize {
        TERMINATORS
            .iter()
            .position(|&end| end == terminator)
            .and_then(|at| self.terminators.get(at))
            .copied()
            .unwrap_or_default()
    }

    /// Each G and M code used, as its address and its value without trailing
    /// zeros in the fraction, with its number of uses, by address and then by
    /// value (T-2.1).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("G0 X1\nG01 X2 F100\nG1.0 X3\nM30\n", Dialect::fanuc_mill())?;
    /// let stats = statistics(program.lines());
    /// let codes: Vec<_> = stats.codes().iter().map(|(&(a, c), &n)| format!("{a}{c}:{n}")).collect();
    /// assert_eq!(codes, ["G0:1", "G1:2", "M30:1"]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn codes(&self) -> &BTreeMap<(char, Decimal), usize> {
        &self.codes
    }

    /// Each tool named, once, in the order of the first word that names it
    /// (T-2.2).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("T12 M6\nT3 M6\nT12 M6\n", Dialect::fanuc_mill())?;
    /// assert_eq!(statistics(program.lines()).tools(), [12, 3]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn tools(&self) -> &[i64] {
        &self.tools
    }

    /// The least and the greatest feed written, or `None` without a feed word
    /// whose value is a number (T-2.3).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("G1 X1 F300\nG1 X2 F80.0\nF80\n", Dialect::fanuc_mill())?;
    /// let feeds = statistics(program.lines()).feeds().unwrap();
    /// // Of equal values, the earlier word's is kept, as written.
    /// assert_eq!(feeds.start().to_string(), "80.0");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn feeds(&self) -> Option<RangeInclusive<Decimal>> {
        self.feeds.map(|(least, greatest)| least..=greatest)
    }

    /// The least and the greatest spindle speed written, or `None` without a
    /// speed word whose value is a number (T-2.3).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("S1200 M3\nS#1\nS800\n", Dialect::fanuc_mill())?;
    /// let speeds = statistics(program.lines()).speeds().unwrap();
    /// assert_eq!((speeds.start().to_string(), speeds.end().to_string()), ("800".into(), "1200".into()));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn speeds(&self) -> Option<RangeInclusive<Decimal>> {
        self.speeds.map(|(least, greatest)| least..=greatest)
    }

    /// The number of `G` and `M` words that use no code: their value is an
    /// expression or a number that does not fit (T-2.4).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("G#1 X1\nG1 X2\nM#2\n", Dialect::fanuc_mill())?;
    /// let stats = statistics(program.lines());
    /// assert_eq!((stats.codes().len(), stats.codes_left_out()), (1, 2));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn codes_left_out(&self) -> usize {
        self.codes_left_out
    }

    /// The number of tool words that name no tool: their value is not an
    /// integer (T-2.4).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("T1 M6\nT#5 M6\nT2.5\n", Dialect::fanuc_mill())?;
    /// let stats = statistics(program.lines());
    /// assert_eq!((stats.tools(), stats.tools_left_out()), (&[1][..], 2));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn tools_left_out(&self) -> usize {
        self.tools_left_out
    }

    /// The number of feed words whose value is not a number, left out of
    /// [`feeds`](Self::feeds) (T-2.4).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("G1 X1 F200\nG1 X2 F#1\n", Dialect::fanuc_mill())?;
    /// let stats = statistics(program.lines());
    /// // The range holds one feed of two.
    /// assert_eq!((stats.feeds().unwrap().end().to_string(), stats.feeds_left_out()), ("200".into(), 1));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn feeds_left_out(&self) -> usize {
        self.feeds_left_out
    }

    /// The number of speed words whose value is not a number, left out of
    /// [`speeds`](Self::speeds) (T-2.4).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::statistics;
    ///
    /// let program = Program::new("S[#1*2] M3\n", Dialect::fanuc_mill())?;
    /// let stats = statistics(program.lines());
    /// assert_eq!((stats.speeds(), stats.speeds_left_out()), (None, 1));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn speeds_left_out(&self) -> usize {
        self.speeds_left_out
    }
}

/// The statistics of `lines`, read once (T-1.1).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::stats::statistics;
///
/// let program = Program::new("O1\nT1 M6\nG0 X0 S900 M3\nM30\n", Dialect::fanuc_mill())?;
/// let stats = statistics(program.lines());
/// assert_eq!((stats.lines(), stats.tools().len(), stats.codes().len()), (4, 1, 4));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn statistics(lines: Lines<'_>) -> Statistics {
    let mut stats = Statistics::new();
    for line in lines {
        stats.add(line);
    }
    stats
}

/// The place of `kind` in [`Statistics`]'s counts.
const fn kind_slot(kind: LineKind) -> usize {
    match kind {
        LineKind::Blank => 0,
        LineKind::Header => 1,
        LineKind::Comment => 2,
        LineKind::Motion => 3,
        LineKind::Prep => 4,
        LineKind::MCode => 5,
        LineKind::Other => 6,
    }
}

/// Widens `range` to hold `value`; of equal values the one already held stays
/// (T-2.3, T-3.2).
fn widen(range: &mut Option<(Decimal, Decimal)>, value: Decimal) {
    *range = Some(match *range {
        None => (value, value),
        Some((least, greatest)) => (
            if value < least { value } else { least },
            if value > greatest { value } else { greatest },
        ),
    });
}

#[cfg(feature = "state")]
pub use motion::{MotionStatistics, motion_statistics};

#[cfg(feature = "state")]
mod motion {
    use core::fmt;
    use core::ops::RangeInclusive;

    use super::widen;
    use crate::modal::{FeedMode, Motion, SpeedMode, Units};
    use crate::number::Decimal;
    use crate::path::{PathLengths, measure};
    use crate::program::{Line, Program};
    use crate::state::{State, states};

    /// Statistics that need the modal state: the extent of each axis, the
    /// path lengths, and the motion lines in each of the units and feed modes
    /// (T-3; feature `state`).
    ///
    /// Created by [`motion_statistics`], or by [`new`](Self::new) and
    /// [`add`](Self::add).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::motion_statistics;
    ///
    /// let program = Program::new("G90 G0 X0 Y0\nG1 X30 Y40 F100\n", Dialect::fanuc_mill())?;
    /// let stats = motion_statistics(&program, 3);
    /// assert_eq!(stats.path().cutting().to_string(), "50.000");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[derive(Clone, Copy, PartialEq, Eq)]
    #[cfg_attr(docsrs, doc(cfg(feature = "state")))]
    pub struct MotionStatistics {
        /// The extent of each letter, `A` to `Z`.
        extents: [Option<(Decimal, Decimal)>; 26],
        path: PathLengths,
        digits: u8,
        /// Motion lines by units, in the order of `units_slot`.
        units: [usize; 2],
        /// Fed motion lines by feed mode, in the order of `feed_slot`.
        feed_modes: [usize; 2],
        /// Fed motion lines by speed mode, in the order of `speed_slot`.
        speed_modes: [usize; 2],
    }

    impl MotionStatistics {
        /// The motion statistics of no lines, path lengths to be rounded to
        /// `digits` fraction digits (M-4.1).
        ///
        /// ```
        /// use nclex::stats::MotionStatistics;
        ///
        /// let stats = MotionStatistics::new(3);
        /// assert!(stats.extent('X').is_none());
        /// assert_eq!(stats.path().total().to_string(), "0.000");
        /// ```
        #[must_use]
        pub fn new(digits: u8) -> Self {
            Self {
                extents: [None; 26],
                path: PathLengths::new(digits),
                digits,
                units: [0; 2],
                feed_modes: [0; 2],
                speed_modes: [0; 2],
            }
        }

        /// Adds a line with its state, as a walk of the program's states
        /// gives them (T-3.1).
        ///
        /// ```
        /// use nclex::dialect::Dialect;
        /// use nclex::program::Program;
        /// use nclex::state::states;
        /// use nclex::stats::{MotionStatistics, Statistics};
        ///
        /// let program = Program::new("T1 M6\nG90 G0 X5 Y5\nG1 X-5 F100\n", Dialect::fanuc_mill())?;
        /// // One walk for both.
        /// let (mut stats, mut motion) = (Statistics::new(), MotionStatistics::new(3));
        /// for (line, state) in states(&program) {
        ///     stats.add(line);
        ///     motion.add(line, &state);
        /// }
        /// let x = motion.extent('X').unwrap();
        /// assert_eq!((x.start().to_string(), x.end().to_string()), ("-5".into(), "5".into()));
        /// assert_eq!(stats.tools(), [1]);
        /// # Ok::<(), Box<dyn std::error::Error>>(())
        /// ```
        pub fn add(&mut self, line: Line<'_>, state: &State) {
            let dialect = line.dialect();
            for axis in dialect.axes() {
                let (Some(at), Some(extent)) = (state.position(axis), self.extent_mut(axis)) else {
                    continue;
                };
                widen(extent, at);
            }
            if let Some(measure) = measure(line, state, dialect, self.digits) {
                self.path.add(measure);
            }
            if state.moves() {
                if let Some(count) = self.units.get_mut(units_slot(state.units())) {
                    *count += 1;
                }
                let fed = !matches!(state.motion(), Some(Motion::Rapid) | None);
                if let Some(count) = self.feed_modes.get_mut(feed_slot(state.feed_mode())) {
                    *count += usize::from(fed);
                }
                if let Some(count) = self.speed_modes.get_mut(speed_slot(state.speed_mode())) {
                    *count += usize::from(fed);
                }
            }
        }

        /// The least and the greatest known position of `axis` (either case)
        /// at the end of a line, or `None` if it is never known (T-3.2).
        /// These are the ends of lines: an arc can pass outside them.
        ///
        /// ```
        /// use nclex::dialect::Dialect;
        /// use nclex::program::Program;
        /// use nclex::stats::motion_statistics;
        ///
        /// let program = Program::new("G90 G0 Z5\nG1 Z-2.5 F50\nG0 Z5\n", Dialect::fanuc_mill())?;
        /// let z = motion_statistics(&program, 3).extent('z').unwrap();
        /// assert_eq!((z.start().to_string(), z.end().to_string()), ("-2.5".into(), "5".into()));
        /// # Ok::<(), Box<dyn std::error::Error>>(())
        /// ```
        #[must_use]
        pub fn extent(&self, axis: char) -> Option<RangeInclusive<Decimal>> {
            let (least, greatest) = (*self.extents.get(slot(axis)?)?)?;
            Some(least..=greatest)
        }

        /// The path lengths of the lines (T-3.3), as
        /// [`path_lengths`](crate::path::path_lengths) gives them.
        ///
        /// ```
        /// use nclex::dialect::Dialect;
        /// use nclex::path::path_lengths;
        /// use nclex::program::Program;
        /// use nclex::stats::motion_statistics;
        ///
        /// let program = Program::new("G0 X0 Y0\nG1 X3 Y4 F100\nG0 X0\n", Dialect::fanuc_mill())?;
        /// let path = motion_statistics(&program, 2).path();
        /// assert_eq!(path, path_lengths(&program, 2));
        /// assert_eq!((path.cutting().to_string(), path.rapid().to_string()), ("5.00".into(), "3.00".into()));
        /// # Ok::<(), Box<dyn std::error::Error>>(())
        /// ```
        #[must_use]
        pub const fn path(&self) -> PathLengths {
            self.path
        }

        /// The number of motion lines (M-2.7) in `units` (T-3.4). With motion
        /// lines in both units, the path lengths and the extents mix them.
        ///
        /// ```
        /// use nclex::dialect::Dialect;
        /// use nclex::modal::Units;
        /// use nclex::program::Program;
        /// use nclex::stats::motion_statistics;
        ///
        /// let program = Program::new("G21 G0 X0\nG1 X10 F100\nG20 G1 X1\n", Dialect::fanuc_mill())?;
        /// let stats = motion_statistics(&program, 3);
        /// assert_eq!((stats.moves_in(Units::Millimetre), stats.moves_in(Units::Inch)), (2, 1));
        /// # Ok::<(), Box<dyn std::error::Error>>(())
        /// ```
        #[must_use]
        pub fn moves_in(&self, units: Units) -> usize {
            self.units
                .get(units_slot(units))
                .copied()
                .unwrap_or_default()
        }

        /// The number of motion lines whose motion is linear, an arc or a
        /// canned cycle, in feed mode `mode` (T-3.4). With such lines in both
        /// modes, the range of feeds (T-2.3) mixes them.
        ///
        /// ```
        /// use nclex::dialect::Dialect;
        /// use nclex::modal::FeedMode;
        /// use nclex::program::Program;
        /// use nclex::stats::motion_statistics;
        ///
        /// let program = Program::new("G0 X0\nG94 G1 X10 F100\nG95 G1 X20 F0.2\n", Dialect::fanuc_mill())?;
        /// let stats = motion_statistics(&program, 3);
        /// // The rapid line has no feed.
        /// let modes = [FeedMode::PerMinute, FeedMode::PerRevolution].map(|mode| stats.feed_moves_in(mode));
        /// assert_eq!(modes, [1, 1]);
        /// # Ok::<(), Box<dyn std::error::Error>>(())
        /// ```
        #[must_use]
        pub fn feed_moves_in(&self, mode: FeedMode) -> usize {
            self.feed_modes
                .get(feed_slot(mode))
                .copied()
                .unwrap_or_default()
        }

        /// The number of motion lines whose motion is linear, an arc or a
        /// canned cycle, in speed mode `mode` (T-3.4). With such lines in
        /// both modes, the range of speeds (T-2.3) mixes spindle speeds and
        /// surface speeds.
        ///
        /// ```
        /// use nclex::dialect::Dialect;
        /// use nclex::modal::SpeedMode;
        /// use nclex::program::Program;
        /// use nclex::stats::motion_statistics;
        ///
        /// let text = "G97 S1000 M3\nG1 X50 Z0 F0.2\nG96 S180\nG1 X20\nX10\n";
        /// let stats = motion_statistics(&Program::new(text, Dialect::fanuc_turn())?, 3);
        /// let modes = [SpeedMode::Rpm, SpeedMode::Surface].map(|mode| stats.speed_moves_in(mode));
        /// assert_eq!(modes, [1, 2]);
        /// # Ok::<(), Box<dyn std::error::Error>>(())
        /// ```
        #[must_use]
        pub fn speed_moves_in(&self, mode: SpeedMode) -> usize {
            self.speed_modes
                .get(speed_slot(mode))
                .copied()
                .unwrap_or_default()
        }

        fn extent_mut(&mut self, axis: char) -> Option<&mut Option<(Decimal, Decimal)>> {
            self.extents.get_mut(slot(axis)?)
        }
    }

    impl fmt::Debug for MotionStatistics {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            struct Extents<'a>(&'a [Option<(Decimal, Decimal)>; 26]);
            impl fmt::Debug for Extents<'_> {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    let known = (b'A'..=b'Z').zip(self.0).filter_map(|(letter, extent)| {
                        extent.map(|(least, greatest)| (char::from(letter), least..=greatest))
                    });
                    f.debug_map().entries(known).finish()
                }
            }
            /// Counts by key, as a map.
            struct Counts<K, const N: usize>([(K, usize); N]);
            impl<K: fmt::Debug, const N: usize> fmt::Debug for Counts<K, N> {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.debug_map()
                        .entries(self.0.iter().map(|(key, count)| (key, count)))
                        .finish()
                }
            }
            let units = [Units::Millimetre, Units::Inch].map(|units| (units, self.moves_in(units)));
            let modes = [FeedMode::PerMinute, FeedMode::PerRevolution]
                .map(|mode| (mode, self.feed_moves_in(mode)));
            let speed_modes =
                [SpeedMode::Rpm, SpeedMode::Surface].map(|mode| (mode, self.speed_moves_in(mode)));
            f.debug_struct("MotionStatistics")
                .field("extents", &Extents(&self.extents))
                .field("path", &self.path)
                .field("moves_in", &Counts(units))
                .field("feed_moves_in", &Counts(modes))
                .field("speed_moves_in", &Counts(speed_modes))
                .finish_non_exhaustive()
        }
    }

    /// The motion statistics of a program, from one walk of its states
    /// (T-3.1), path lengths rounded to `digits` fraction digits.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::stats::motion_statistics;
    ///
    /// let program = Program::new("G90 G0 X0 Y0\nG1 X100 F200\nG0 Y-20\n", Dialect::fanuc_mill())?;
    /// let stats = motion_statistics(&program, 3);
    /// let y = stats.extent('Y').unwrap();
    /// assert_eq!((y.start().to_string(), y.end().to_string()), ("-20".into(), "0".into()));
    /// assert_eq!(stats.path().total().to_string(), "120.000");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    #[cfg_attr(docsrs, doc(cfg(feature = "state")))]
    pub fn motion_statistics(program: &Program, digits: u8) -> MotionStatistics {
        let mut stats = MotionStatistics::new(digits);
        let mut walk = states(program);
        while let Some(line) = walk.advance() {
            stats.add(line, walk.state());
        }
        stats
    }

    /// The place of `units` in [`MotionStatistics`]'s counts.
    const fn units_slot(units: Units) -> usize {
        match units {
            Units::Millimetre => 0,
            Units::Inch => 1,
        }
    }

    /// The place of `mode` in [`MotionStatistics`]'s counts.
    const fn feed_slot(mode: FeedMode) -> usize {
        match mode {
            FeedMode::PerMinute => 0,
            FeedMode::PerRevolution => 1,
        }
    }

    /// The place of `mode` in [`MotionStatistics`]'s counts.
    const fn speed_slot(mode: SpeedMode) -> usize {
        match mode {
            SpeedMode::Rpm => 0,
            SpeedMode::Surface => 1,
        }
    }

    /// The place of the axis letter `axis` (either case), `A` to `Z`.
    fn slot(axis: char) -> Option<usize> {
        let letter = u8::try_from(axis).ok()?.to_ascii_uppercase();
        letter
            .is_ascii_uppercase()
            .then(|| usize::from(letter - b'A'))
    }
}
