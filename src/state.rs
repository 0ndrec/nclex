//! The modal state of a program at every line (feature `state`).
//!
//! The state of a line is what the control is doing there: the motion mode,
//! plane, distance mode, tool, feed, spindle, coolant, and where each axis is at
//! the start and at the end of the line. It is computed by applying the words of
//! each line in turn, as the [state specification] defines; nothing is executed.
//!
//! ```
//! use nclex::dialect::Dialect;
//! use nclex::modal::{Distance, Motion};
//! use nclex::program::Program;
//! use nclex::state::states;
//!
//! let program = Program::new("G0 X10 Y5\nG91 G1 X2.5 F300\n", Dialect::fanuc_mill())?;
//! let (_, state) = states(&program).nth(1).unwrap();
//! assert_eq!(state.motion(), Some(Motion::Linear));
//! assert_eq!(state.distance(), Distance::Incremental);
//! assert_eq!(state.start('X').map(|x| x.to_string()).as_deref(), Some("10"));
//! assert_eq!(state.position('X').map(|x| x.to_string()).as_deref(), Some("12.5"));
//! assert_eq!(state.position('Y').map(|y| y.to_string()).as_deref(), Some("5"));
//! # Ok::<(), nclex::program::ProgramError>(())
//! ```
//!
//! [state specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/state.md

use core::fmt;
use core::iter::FusedIterator;
use core::num::NonZeroUsize;
use core::ops::Range;

use alloc::vec::Vec;

use crate::dialect::{AXIS_WORDS, Dialect, Effects, WordRole, group};
use crate::lex::{LineKind, Value};
use crate::modal::{
    Compensation, Distance, Effect, FeedMode, LengthCompensation, Motion, Plane, SpeedMode,
    Spindle, Units,
};
use crate::number::Decimal;
use crate::program::{Change, Line, LineTokens, Lines, Program, SeeTokens};

/// The modal state of one line (M-2.1): the values in effect for the line, and
/// the position of each axis at its start and end.
///
/// A value that a program gives by an expression is unknown (`None`), as
/// nothing is executed: the feed after `F#1`, the tool after `T#2`. The modes
/// are as the codes written as numbers set them: a `G#1` changes none,
/// whatever code the control reads there
/// ([`Statistics::codes_left_out`](crate::stats::Statistics::codes_left_out)
/// counts such words).
///
/// A state is a fixed-size value; walking a program allocates nothing.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Motion, Spindle, Units};
/// use nclex::program::Program;
/// use nclex::state::states;
///
/// let program = Program::new("G21 G90 G0 X10 Y5\nT1 M6\nS1200 M3\nG1 Z-2 F150", Dialect::fanuc_mill())?;
/// let (_, state) = states(&program).last().unwrap();
/// assert_eq!(state.motion(), Some(Motion::Linear));
/// assert_eq!(state.units(), Units::Millimetre);
/// assert_eq!((state.tool(), state.spindle()), (Some(1), Spindle::Clockwise));
/// assert_eq!(state.feed().map(|f| f.to_string()).as_deref(), Some("150"));
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Clone)]
pub struct State {
    motion: Option<Motion>,
    plane: Plane,
    distance: Distance,
    compensation: Compensation,
    length_compensation: LengthCompensation,
    units: Units,
    feed_mode: FeedMode,
    speed_mode: SpeedMode,
    tool: Option<i64>,
    radius_offset: Option<i64>,
    length_offset: Option<i64>,
    feed: Option<Decimal>,
    speed: Option<Decimal>,
    speed_limit: Option<Decimal>,
    spindle: Spindle,
    coolant: bool,
    moves: bool,
    axes: Axes,
    /// Bit `i`: the clamp of slot `i` is known (M-2.9).
    clamp_known: u32,
    /// Bit `i`: slot `i` is clamped, when its clamp is known.
    clamped: u32,
}

impl State {
    /// The state before the first line of a program (M-2.2): its plane and
    /// units are the dialect's defaults.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::{Distance, Plane, Units};
    /// use nclex::state::State;
    ///
    /// let state = State::initial(&Dialect::fanuc_mill());
    /// assert_eq!((state.plane(), state.distance()), (Plane::XY, Distance::Absolute));
    /// assert_eq!(state.units(), Units::Millimetre);
    /// assert_eq!(state.position('X'), None);
    /// assert_eq!(State::initial(&Dialect::fanuc_turn()).plane(), Plane::ZX);
    /// ```
    ///
    /// The feed mode is the dialect's too, per revolution on a Fanuc lathe:
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::FeedMode;
    /// use nclex::state::State;
    ///
    /// let lathe = State::initial(&Dialect::fanuc_turn());
    /// assert_eq!(lathe.feed_mode(), FeedMode::PerRevolution);
    /// ```
    #[must_use]
    pub fn initial(dialect: &Dialect) -> Self {
        Self {
            motion: None,
            plane: dialect.default_plane(),
            distance: Distance::Absolute,
            compensation: Compensation::Off,
            length_compensation: LengthCompensation::Off,
            units: dialect.default_units(),
            feed_mode: dialect.default_feed_mode(),
            speed_mode: SpeedMode::Rpm,
            tool: None,
            radius_offset: None,
            length_offset: None,
            feed: None,
            speed: None,
            speed_limit: None,
            spindle: Spindle::Stopped,
            coolant: false,
            moves: false,
            axes: Axes::UNKNOWN,
            clamp_known: 0,
            clamped: 0,
        }
    }

    /// The motion mode, if one is active.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G0 X1\nG81 Z-5 R1\nG80", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.motion(), None);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn motion(&self) -> Option<Motion> {
        self.motion
    }

    /// The plane of arcs.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::Plane;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G18\nG2 X10 Z-5 R5", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.plane(), Plane::ZX);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn plane(&self) -> Plane {
        self.plane
    }

    /// The distance mode.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::Distance;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G91\nG0 X5", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.distance(), Distance::Incremental);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn distance(&self) -> Distance {
        self.distance
    }

    /// Cutter radius compensation.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::Compensation;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G41 D1 G1 X10 F100", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.compensation(), Compensation::Left);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn compensation(&self) -> Compensation {
        self.compensation
    }

    /// Tool length compensation.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::LengthCompensation;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G43 H1 Z50\nG0 X1\nG49\n", Dialect::fanuc_mill())?;
    /// let modes: Vec<_> = states(&program).map(|(_, s)| s.length_compensation()).collect();
    /// assert_eq!(modes, [
    ///     LengthCompensation::Positive,
    ///     LengthCompensation::Positive,
    ///     LengthCompensation::Off,
    /// ]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn length_compensation(&self) -> LengthCompensation {
        self.length_compensation
    }

    /// The units: the dialect's default units until a code sets them (M-2.2).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::Units;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G0 X1\nG20\n", Dialect::fanuc_mill())?;
    /// let units: Vec<_> = states(&program).map(|(_, state)| state.units()).collect();
    /// assert_eq!(units, [Units::Millimetre, Units::Inch]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn units(&self) -> Units {
        self.units
    }

    /// The feed mode.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::FeedMode;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G95 G1 X10 F0.2", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.feed_mode(), FeedMode::PerRevolution);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn feed_mode(&self) -> FeedMode {
        self.feed_mode
    }

    /// The speed mode: what the speed word is (M-2.5). A program starts in
    /// revolutions per minute.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::SpeedMode;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G96 S200 M3\nG97 S1500", Dialect::fanuc_turn())?;
    /// let modes: Vec<_> = states(&program).map(|(_, state)| state.speed_mode()).collect();
    /// assert_eq!(modes, [SpeedMode::Surface, SpeedMode::Rpm]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn speed_mode(&self) -> SpeedMode {
        self.speed_mode
    }

    /// The tool number, if known.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("T12 M6\nG0 X0", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.tool(), Some(12));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn tool(&self) -> Option<i64> {
        self.tool
    }

    /// The cutter radius offset number, if known.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G41 D7 G1 X10 F100", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.radius_offset(), Some(7));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn radius_offset(&self) -> Option<i64> {
        self.radius_offset
    }

    /// The tool length offset number, if known.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G43 H3 Z50", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.length_offset(), Some(3));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn length_offset(&self) -> Option<i64> {
        self.length_offset
    }

    /// The feed rate, if known: not before the first feed word, nor after one
    /// whose value is not a number, as `F#1`, until the next (M-2.5).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G1 X10 F250.5\nX20\nX30 F#1\n", Dialect::fanuc_mill())?;
    /// let feeds: Vec<_> = states(&program)
    ///     .map(|(_, state)| state.feed().map(|f| f.to_string()))
    ///     .collect();
    /// assert_eq!(feeds[1].as_deref(), Some("250.5"));
    /// assert_eq!(feeds[2], None);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn feed(&self) -> Option<Decimal> {
        self.feed
    }

    /// The spindle speed, if known: not before the first speed word, nor after
    /// one whose value is not a number, as `S#1`, or a change of the speed
    /// mode without one, until the next (M-2.5).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("S8000 M3\nS#1\n", Dialect::fanuc_mill())?;
    /// let speeds: Vec<_> = states(&program)
    ///     .map(|(_, state)| state.speed().map(|s| s.to_string()))
    ///     .collect();
    /// assert_eq!(speeds[0].as_deref(), Some("8000"));
    /// assert_eq!(speeds[1], None);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn speed(&self) -> Option<Decimal> {
        self.speed
    }

    /// The highest spindle speed the control allows, if known: the speed
    /// word of the last line whose code has the effect `speed-limit`, if its
    /// value is a number (M-2.5).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G50 S3000\nG96 S200 M3", Dialect::fanuc_turn())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.speed_limit().map(|s| s.to_string()).as_deref(), Some("3000"));
    /// assert_eq!(state.speed().map(|s| s.to_string()).as_deref(), Some("200"));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn speed_limit(&self) -> Option<Decimal> {
        self.speed_limit
    }

    /// The spindle.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::Spindle;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("S8000 M3\nM5", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.spindle(), Spindle::Stopped);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn spindle(&self) -> Spindle {
        self.spindle
    }

    /// Whether coolant is on.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("M8\nG0 X1", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert!(state.coolant());
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn coolant(&self) -> bool {
        self.coolant
    }

    /// Whether the line is a motion line (M-2.7): a line of kind motion with a
    /// motion mode active.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G0 X1\nM8\nY2\n", Dialect::fanuc_mill())?;
    /// let moves: Vec<_> = states(&program).map(|(_, state)| state.moves()).collect();
    /// assert_eq!(moves, [true, false, true]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn moves(&self) -> bool {
        self.moves
    }

    /// The position of `axis` (either case) at the end of the line, if known.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G0 X10 Y5\nG28 Z0", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.position('x').map(|x| x.to_string()).as_deref(), Some("10"));
    /// // G28 returns Z to a reference position the program does not state.
    /// assert_eq!(state.position('Z'), None);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn position(&self, axis: char) -> Option<Decimal> {
        self.axes.end(slot(axis)?)
    }

    /// The position of `axis` (either case) at the start of the line, if known.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G0 X10\nG1 X25 F100", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.start('X').map(|x| x.to_string()).as_deref(), Some("10"));
    /// assert_eq!(state.position('X').map(|x| x.to_string()).as_deref(), Some("25"));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn start(&self, axis: char) -> Option<Decimal> {
        self.axes.start(slot(axis)?)
    }

    /// Whether `axis` (either case) is clamped (`true`) or unclamped, if known
    /// (M-2.9): unknown at the start of a program, as nclex cannot know
    /// whether a brake was engaged before it, and after a call.
    ///
    /// ```
    /// use nclex::dialect::{Code, Dialect};
    /// use nclex::modal::Effect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let m10 = Code::new().with_effect(Effect::AxisClamp(true))?.with_clamp_axes(['B'])?;
    /// let shop = Dialect::fanuc_mill().with_code('M', "10".parse()?, m10)?;
    /// let program = Program::new("G0 B0\nM10\n", shop)?;
    /// let clamps: Vec<_> = states(&program).map(|(_, state)| state.clamped('B')).collect();
    /// assert_eq!(clamps, [None, Some(true)]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn clamped(&self, axis: char) -> Option<bool> {
        let bit = bit(slot(axis)?);
        (self.clamp_known & bit != 0).then_some(self.clamped & bit != 0)
    }

    /// The clamped axes, bit `i` for the slot `i` (M-2.9), for lint.
    #[cfg(feature = "lint")]
    pub(crate) const fn clamped_slots(&self) -> u32 {
        self.clamped & self.clamp_known
    }

    /// The axes of `slots` that the line moves: known at only one end, or at
    /// both ends with different values (M-4.2). Only the axes the line set
    /// can have moved.
    #[cfg(feature = "lint")]
    pub(crate) fn moved_of(&self, slots: u32) -> u32 {
        let mut left = slots & self.axes.moved;
        let mut moved = 0;
        while left != 0 {
            let slot = left.trailing_zeros() as usize;
            left &= left - 1;
            match (self.axes.start(slot), self.axes.end(slot)) {
                (None, None) => {}
                (Some(start), Some(end)) if start == end => {}
                _ => moved |= bit(slot),
            }
        }
        moved
    }

    /// Clamps (`on`) or unclamps the axes of `slots` (M-2.9).
    const fn clamp(&mut self, slots: u32, on: bool) {
        self.clamp_known |= slots;
        if on {
            self.clamped |= slots;
        } else {
            self.clamped &= !slots;
        }
    }

    /// Whether the line moves an axis other than `X`, `Y` and `Z`: one known
    /// at only one end, or at both ends with different values (M-4.2). Only
    /// the axes the line set can have moved.
    pub(crate) fn moves_other_axis(&self) -> bool {
        // The slots of `X`, `Y` and `Z`.
        const XYZ: u32 = bit(23) | bit(24) | bit(25);
        let mut others = self.axes.moved & !XYZ;
        while others != 0 {
            let slot = others.trailing_zeros() as usize;
            others &= others - 1;
            match (self.axes.start(slot), self.axes.end(slot)) {
                (None, None) => {}
                (Some(start), Some(end)) if start == end => {}
                _ => return true,
            }
        }
        false
    }

    /// Applies `line` (M-2.3 to M-2.7), reading its packed tokens: one pass
    /// for the line's kind, one over its words, and one over its axis words if
    /// it has any. `tests::apply_reference` is the same rules over decoded
    /// tokens, and a property test keeps the two equal.
    fn apply(&mut self, line: Line<'_>, words: &Words<'_>) {
        self.apply_seeing(line, words, &mut ());
    }

    /// [`apply`](Self::apply), showing `see` every token of the line and
    /// whether the lexer found a problem in it, from the pass that finds the
    /// line's kind; gives that kind.
    #[inline]
    fn apply_seeing<'p>(
        &mut self,
        line: Line<'p>,
        words: &Words<'_>,
        see: &mut impl SeeTokens<'p>,
    ) -> LineKind {
        self.axes.moved = 0;
        self.moves = false;
        let tokens = line.tokens();
        let kind = tokens.clone().kind_seeing(words.dialect, see);
        if !kind.changes_state() {
            return kind;
        }
        let mut axis_words = None;
        let mut has_axis_word = false;
        // Whether the line has a `G` code the dialect does not know, and
        // whether one of its codes sets a motion mode (M-2.6).
        let (mut unknown, mut own_motion) = (false, false);
        let speed_mode = self.speed_mode;
        // Whether the line has a speed word, the value of the last one, if
        // known, and whether a code of the line has the effect `speed-limit`
        // (M-2.5).
        let (mut speed_set, mut speed) = (false, None);
        let mut limit = false;
        let mut pass = tokens.clone();
        while let Some((address, value)) = pass.next_word_value() {
            let Ok(address) = u8::try_from(address) else {
                continue;
            };
            if words.axis_of(address).is_some() {
                has_axis_word = true;
            } else if address == b'G' || address == b'M' {
                if let Value::Number(code) = value {
                    let mut has_effect = false;
                    for effect in words.effects(address, code) {
                        has_effect = true;
                        if group(effect) == AXIS_WORDS {
                            axis_words = Some(effect);
                        }
                        own_motion |= matches!(effect, Effect::Motion(_));
                        limit |= effect == Effect::SpeedLimit;
                        if let Effect::AxisClamp(on) = effect {
                            self.clamp(words.dialect.clamp_slots(address, code), on);
                        }
                        self.take(effect);
                    }
                    // A code with an effect is known (D-1.3).
                    unknown |= !has_effect && address == b'G' && words.is_unknown_g(code);
                }
            } else if address == words.block {
                // The block number has no effect.
            } else if address == words.tool {
                self.take_tool(integer(value), words.tool_divisor);
            } else if address == words.radius_offset {
                self.radius_offset = integer(value);
            } else if address == words.length_offset {
                self.length_offset = integer(value);
            } else if address == words.feed {
                self.feed = number(value);
            } else if address == words.speed {
                (speed_set, speed) = (true, number(value));
            }
        }
        match (speed_set, limit) {
            (true, true) => self.speed_limit = speed,
            (true, false) => self.speed = speed,
            (false, _) => {}
        }
        if self.speed_mode != speed_mode && (!speed_set || limit) {
            // The mode changed and the line has no word for the speed: the
            // spindle turns at a speed the program does not state (M-2.5).
            self.speed = None;
        }
        if unknown && !own_motion && axis_words.is_none() {
            // The axis words may be a move, a centre or arguments: their axes
            // end where the program does not say, as after a reference return
            // (M-2.6).
            axis_words = Some(Effect::ReferenceReturn);
        } else if let (None, Some(Motion::Cycle(code))) = (axis_words, self.motion) {
            // A cycle's later lines read their axis words as its first (M-2.5).
            axis_words = words
                .effects(b'G', Decimal::from_valid_parts(i64::from(code), 0))
                .iter()
                .find(|&effect| group(effect) == AXIS_WORDS);
        }
        match axis_words {
            Some(Effect::NoMove) => {}
            Some(Effect::Call) => {
                self.forget_axes(words);
                // What the line calls may clamp or unclamp (M-2.9).
                self.clamp_known = 0;
                self.clamped = 0;
            }
            _ if has_axis_word => self.move_axes(tokens, words, axis_words),
            _ => {}
        }
        self.moves = kind == LineKind::Motion
            && self.motion.is_some()
            && matches!(axis_words, None | Some(Effect::ReferenceReturn));
        kind
    }

    /// Applies the effect of a G or M code.
    const fn take(&mut self, effect: Effect) {
        match effect {
            Effect::Motion(motion) => self.motion = Some(motion),
            Effect::CancelCycle => self.motion = None,
            Effect::Plane(plane) => self.plane = plane,
            Effect::Distance(distance) => self.distance = distance,
            Effect::Compensation(compensation) => self.compensation = compensation,
            Effect::LengthCompensation(mode) => self.length_compensation = mode,
            Effect::Units(units) => self.units = units,
            Effect::FeedMode(mode) => self.feed_mode = mode,
            Effect::SpeedMode(mode) => self.speed_mode = mode,
            Effect::Spindle(spindle) => self.spindle = spindle,
            Effect::Coolant(on) => self.coolant = on,
            // The effects of the axis-words group decide what the axis words
            // do (M-2.6); lint reads the others (D-1.4). None changes a mode.
            // The speed word of a line with `speed-limit` is applied after
            // its other words (M-2.5). A clamp code is applied with its clamp
            // axes, which the effect does not hold (M-2.9).
            Effect::SpeedLimit
            | Effect::ReferenceReturn
            | Effect::NoMove
            | Effect::Call
            | Effect::SetPosition
            | Effect::AxisClamp(_)
            | Effect::ToolChange
            | Effect::ProgramEnd => {}
        }
    }

    /// Applies a tool word whose value is `value` if an integer: with tool
    /// offset digits, whose divisor is `divisor`, it sets the tool and both
    /// offsets (M-2.5).
    const fn take_tool(&mut self, value: Option<i64>, divisor: Option<i64>) {
        let Some(divisor) = divisor else {
            self.tool = value;
            return;
        };
        let (tool, offset) = match value {
            Some(value) if value >= 0 => (Some(value / divisor), Some(value % divisor)),
            _ => (None, None),
        };
        self.tool = tool;
        self.radius_offset = offset;
        self.length_offset = offset;
    }

    /// Makes every axis of the dialect unknown, after a call (M-2.6).
    fn forget_axes(&mut self, words: &Words<'_>) {
        for slot in 0..AXES {
            if words.axes & bit(slot) != 0 {
                self.axes.set(slot, None);
            }
        }
    }

    /// Moves the axes of the line's axis words, in order, by the line's effect
    /// of the axis-words group, if any (M-2.6).
    fn move_axes(
        &mut self,
        mut tokens: LineTokens<'_>,
        words: &Words<'_>,
        axis_words: Option<Effect>,
    ) {
        while let Some((address, value)) = tokens.next_word_value() {
            let Some((slot, by_address)) = u8::try_from(address)
                .ok()
                .and_then(|address| words.axis_of(address))
            else {
                continue;
            };
            self.move_axis(slot, value, axis_words, by_address);
        }
    }

    /// Moves one axis by one word, `incremental` for a word of its incremental
    /// address (M-2.6).
    fn move_axis(
        &mut self,
        slot: usize,
        value: Value<'_>,
        axis_words: Option<Effect>,
        incremental: bool,
    ) {
        let end = match value {
            _ if axis_words == Some(Effect::ReferenceReturn) => None,
            Value::Number(value) => {
                let by = incremental
                    || (axis_words != Some(Effect::SetPosition)
                        && self.distance == Distance::Incremental);
                if by {
                    self.axes
                        .end(slot)
                        .and_then(|previous| previous.checked_add(value))
                } else {
                    Some(value)
                }
            }
            _ => None,
        };
        self.axes.set(slot, end);
    }
}

impl PartialEq for State {
    /// States are equal when every value and every axis position is.
    fn eq(&self, other: &Self) -> bool {
        // Every field by name, so that a new field does not compile until it
        // is compared here.
        let Self {
            motion,
            plane,
            distance,
            compensation,
            length_compensation,
            units,
            feed_mode,
            speed_mode,
            tool,
            radius_offset,
            length_offset,
            feed,
            speed,
            speed_limit,
            spindle,
            coolant,
            moves,
            axes,
            clamp_known,
            clamped,
        } = self;
        *motion == other.motion
            && *plane == other.plane
            && *distance == other.distance
            && *compensation == other.compensation
            && *length_compensation == other.length_compensation
            && *units == other.units
            && *feed_mode == other.feed_mode
            && *speed_mode == other.speed_mode
            && *tool == other.tool
            && *radius_offset == other.radius_offset
            && *length_offset == other.length_offset
            && *feed == other.feed
            && *speed == other.speed
            && *speed_limit == other.speed_limit
            && *spindle == other.spindle
            && *coolant == other.coolant
            && *moves == other.moves
            && *clamp_known == other.clamp_known
            && *clamped == other.clamped
            && (0..AXES).all(|slot| {
                axes.start(slot) == other.axes.start(slot) && axes.end(slot) == other.axes.end(slot)
            })
    }
}

impl Eq for State {}

impl State {
    /// Whether `other` is this state exactly: equal, and with every decimal at
    /// the same scale (M-3.3).
    fn is_identical(&self, other: &Self) -> bool {
        // Every field by name: the decimals are compared by scale too, and a
        // new field does not compile until it is placed here.
        let Self {
            feed,
            speed,
            speed_limit,
            axes,
            motion: _,
            plane: _,
            distance: _,
            compensation: _,
            length_compensation: _,
            units: _,
            feed_mode: _,
            speed_mode: _,
            tool: _,
            radius_offset: _,
            length_offset: _,
            spindle: _,
            coolant: _,
            moves: _,
            clamp_known: _,
            clamped: _,
        } = self;
        let parts = |value: Option<Decimal>| value.map(|v| (v.mantissa(), v.scale()));
        self == other
            && parts(*feed) == parts(other.feed)
            && parts(*speed) == parts(other.speed)
            && parts(*speed_limit) == parts(other.speed_limit)
            && (0..AXES).all(|slot| {
                parts(axes.start(slot)) == parts(other.axes.start(slot))
                    && parts(axes.end(slot)) == parts(other.axes.end(slot))
            })
    }
}

impl fmt::Debug for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        /// The known clamps, as `B: true`.
        struct Clamps(u32, u32);
        impl fmt::Debug for Clamps {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let mut map = f.debug_map();
                for (slot, letter) in (0..AXES).zip(b'A'..=b'Z') {
                    if self.0 & bit(slot) != 0 {
                        map.entry(&char::from(letter), &(self.1 & bit(slot) != 0));
                    }
                }
                map.finish()
            }
        }
        /// The known positions, as `X: start → end`.
        struct Positions<'a>(&'a Axes);
        impl fmt::Debug for Positions<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let mut map = f.debug_map();
                for (slot, letter) in (0..AXES).zip(b'A'..=b'Z') {
                    let (start, end) = (self.0.start(slot), self.0.end(slot));
                    if start.is_some() || end.is_some() {
                        map.entry(&char::from(letter), &(start, end));
                    }
                }
                map.finish()
            }
        }
        // Every field by name, so that a new field does not compile until it
        // is printed: tests compare states by their printed form.
        let Self {
            motion,
            plane,
            distance,
            compensation,
            length_compensation,
            units,
            feed_mode,
            speed_mode,
            tool,
            radius_offset,
            length_offset,
            feed,
            speed,
            speed_limit,
            spindle,
            coolant,
            moves,
            axes,
            clamp_known,
            clamped,
        } = self;
        f.debug_struct("State")
            .field("motion", motion)
            .field("plane", plane)
            .field("distance", distance)
            .field("compensation", compensation)
            .field("length_compensation", length_compensation)
            .field("units", units)
            .field("feed_mode", feed_mode)
            .field("speed_mode", speed_mode)
            .field("tool", tool)
            .field("radius_offset", radius_offset)
            .field("length_offset", length_offset)
            .field("feed", feed)
            .field("speed", speed)
            .field("speed_limit", speed_limit)
            .field("spindle", spindle)
            .field("coolant", coolant)
            .field("moves", moves)
            .field("positions", &Positions(axes))
            .field("clamps", &Clamps(*clamp_known, *clamped))
            .finish()
    }
}

/// The number of axis slots: one per letter.
const AXES: usize = 26;

/// The slot of an axis letter, in either case.
fn slot(axis: char) -> Option<usize> {
    let letter = u8::try_from(axis).ok()?.to_ascii_uppercase();
    letter
        .is_ascii_uppercase()
        .then(|| usize::from(letter - b'A'))
}

/// Axis positions by letter. The start of an axis is kept only for the axes the
/// line moved; the others start where they end.
#[derive(Clone)]
struct Axes {
    end: [Decimal; AXES],
    /// Bit `i`: the end of slot `i` is known.
    known: u32,
    /// Bit `i`: the line moved slot `i`, so its start is in `start`.
    moved: u32,
    start: [Decimal; AXES],
    /// Bit `i`: the start of moved slot `i` is known.
    start_known: u32,
}

impl Axes {
    const ZERO: Decimal = Decimal::from_valid_parts(0, 0);

    const UNKNOWN: Self = Self {
        end: [Self::ZERO; AXES],
        known: 0,
        moved: 0,
        start: [Self::ZERO; AXES],
        start_known: 0,
    };

    fn end(&self, slot: usize) -> Option<Decimal> {
        Self::get(&self.end, self.known, slot)
    }

    fn start(&self, slot: usize) -> Option<Decimal> {
        if self.moved & bit(slot) == 0 {
            self.end(slot)
        } else {
            Self::get(&self.start, self.start_known, slot)
        }
    }

    fn get(values: &[Decimal; AXES], known: u32, slot: usize) -> Option<Decimal> {
        if known & bit(slot) == 0 {
            None
        } else {
            values.get(slot).copied()
        }
    }

    /// Sets the end of `slot`, keeping its start the first time the line moves
    /// it.
    fn set(&mut self, slot: usize, end: Option<Decimal>) {
        let bit = bit(slot);
        if self.moved & bit == 0 {
            self.moved |= bit;
            if let (Some(start), Some(&previous)) = (self.start.get_mut(slot), self.end.get(slot)) {
                *start = previous;
            }
            self.start_known = (self.start_known & !bit) | (self.known & bit);
        }
        match (end, self.end.get_mut(slot)) {
            (Some(value), Some(stored)) => {
                *stored = value;
                self.known |= bit;
            }
            _ => self.known &= !bit,
        }
    }
}

/// The bit of an axis slot.
const fn bit(slot: usize) -> u32 {
    1 << slot
}

/// The value of a tool or offset word: an integer, or unknown.
fn integer(value: Value<'_>) -> Option<i64> {
    match value {
        Value::Number(value) => value.to_i64(),
        _ => None,
    }
}

/// The value of a feed or speed word: a number, or unknown.
const fn number(value: Value<'_>) -> Option<Decimal> {
    match value {
        Value::Number(value) => Some(value),
        Value::Expression(_) | Value::OutOfRange(_) => None,
    }
}

/// The word addresses of a dialect, as bytes; 0 for a role without one.
struct Words<'p> {
    dialect: &'p Dialect,
    /// The dialect's axes, bit `n` for the letter `A + n`.
    axes: u32,
    /// For the letter `A + n`, the slot of the axis it is the incremental
    /// address of, plus one, or 0 (D-1.7).
    incremental: [u8; 26],
    block: u8,
    tool: u8,
    radius_offset: u8,
    length_offset: u8,
    feed: u8,
    speed: u8,
    /// 10 to the power of the dialect's tool offset digits, if it has them
    /// (D-1.8).
    tool_divisor: Option<i64>,
    /// For `G0`–`G127` then `M0`–`M127`: 1 + the row of the code in the
    /// dialect's tables, or 0 for a code without effects; one load instead of
    /// a search per code word.
    effect_rows: [u16; 2 * INDEXED_CODES as usize],
    /// Whether the dialect's table of `G` codes is complete (D-1.3).
    complete_g: bool,
}

/// The G and M codes below this have their row in [`Words`].
const INDEXED_CODES: u16 = 128;

impl<'p> Words<'p> {
    /// The effects of the code `address``code`, `address` being `G` or `M`.
    #[inline]
    fn effects(&self, address: u8, code: Decimal) -> Effects {
        let whole = code.to_i64().and_then(|code| u16::try_from(code).ok());
        let Some(whole) = whole.filter(|&code| code < INDEXED_CODES) else {
            return self.dialect.effects_of(char::from(address), code);
        };
        let slot = usize::from(whole)
            + if address == b'M' {
                usize::from(INDEXED_CODES)
            } else {
                0
            };
        match self.effect_rows.get(slot) {
            Some(&row) if row > 0 => self.dialect.effects_at(usize::from(row - 1)),
            _ => Effects::NONE,
        }
    }

    /// Whether the dialect does not know the `G` code `code` and lists every
    /// one the control knows (D-1.3), as `unknown-code` judges it.
    #[inline]
    fn is_unknown_g(&self, code: Decimal) -> bool {
        self.complete_g && self.dialect.code('G', code).is_none()
    }

    /// Whether the upper-case letter `address` is an axis of the dialect.
    #[inline]
    const fn is_axis(&self, address: u8) -> bool {
        address.is_ascii_uppercase() && self.axes & (1 << (address - b'A')) != 0
    }

    /// The slot of the axis that a word of the upper-case letter `address`
    /// moves, and whether it moves it by its value whatever the distance
    /// mode (an incremental address, D-1.7); `None` for a word that is not an
    /// axis word.
    #[inline]
    fn axis_of(&self, address: u8) -> Option<(usize, bool)> {
        if self.is_axis(address) {
            return Some((usize::from(address - b'A'), false));
        }
        let n = address.checked_sub(b'A')?;
        match self.incremental.get(usize::from(n)) {
            Some(&slot) if slot > 0 => Some((usize::from(slot - 1), true)),
            _ => None,
        }
    }

    fn of(dialect: &'p Dialect) -> Self {
        let byte = |c: char| u8::try_from(c).unwrap_or(0);
        // A role without an address has 0, which no word has.
        let role = |role| dialect.address(role).map_or(0, byte);
        let axes = dialect
            .axes()
            .filter_map(slot)
            .fold(0, |mask, slot| mask | (1 << slot));
        let mut incremental = [0; 26];
        for (axis, address) in dialect.incremental_addresses() {
            if let (Some(slot), Some(entry)) = (
                slot(axis),
                slot(address).and_then(|n| incremental.get_mut(n)),
            ) {
                *entry = u8::try_from(slot + 1).unwrap_or(0);
            }
        }
        let mut effect_rows = [0; 2 * INDEXED_CODES as usize];
        for (address, code, row) in dialect.effect_rows(INDEXED_CODES) {
            let slot = usize::from(code)
                + if address == b'M' {
                    usize::from(INDEXED_CODES)
                } else {
                    0
                };
            if let (Some(entry), Ok(row)) = (effect_rows.get_mut(slot), u16::try_from(row + 1)) {
                *entry = row;
            }
        }
        Self {
            dialect,
            axes,
            incremental,
            effect_rows,
            complete_g: dialect.has_complete_table('G'),
            block: byte(dialect.block_address()),
            tool: role(WordRole::Tool),
            radius_offset: role(WordRole::RadiusOffset),
            length_offset: role(WordRole::LengthOffset),
            feed: role(WordRole::Feed),
            speed: role(WordRole::Speed),
            tool_divisor: dialect
                .tool_offset_digits()
                .map(|digits| 10_i64.pow(u32::from(digits))),
        }
    }
}

/// The states of the lines of a program, in order (M-3.1).
///
/// As an iterator it yields each line with a copy of its state. To read the
/// states without copying them, call [`advance`](Self::advance) and then
/// [`state`](Self::state).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::state::states;
///
/// let program = Program::new("G0 X1\nX2\nX3\n", Dialect::fanuc_mill())?;
/// let mut walk = states(&program);
/// let mut moves = 0;
/// while walk.advance().is_some() {
///     moves += usize::from(walk.state().moves());
/// }
/// assert_eq!(moves, 3);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
pub struct States<'p> {
    lines: Lines<'p>,
    words: Words<'p>,
    state: State,
}

impl<'p> States<'p> {
    /// Moves to the next line and returns it; its state is then
    /// [`state`](Self::state).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// // Walking without cloning a state per line.
    /// let program = Program::new("T1 M6\nG0 X1\nT2 M6\nG0 X2\n", Dialect::fanuc_mill())?;
    /// let mut walk = states(&program);
    /// let mut tools = Vec::new();
    /// while let Some(line) = walk.advance() {
    ///     if walk.state().moves() {
    ///         tools.push((line.index(), walk.state().tool()));
    ///     }
    /// }
    /// assert_eq!(tools, [(1, Some(1)), (3, Some(2))]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn advance(&mut self) -> Option<Line<'p>> {
        let line = self.lines.next()?;
        self.state.apply(line, &self.words);
        Some(line)
    }

    /// [`advance`](Self::advance), showing `see` every token of the line and
    /// whether the lexer found a problem in it; gives the line and its kind.
    #[cfg(feature = "lint")]
    #[inline]
    pub(crate) fn advance_seeing(
        &mut self,
        see: &mut impl SeeTokens<'p>,
    ) -> Option<(Line<'p>, LineKind)> {
        let line = self.lines.next()?;
        let kind = self.state.apply_seeing(line, &self.words, see);
        Some((line, kind))
    }

    /// The effects of the code `address``code` in the walk's dialect,
    /// `address` being `G` or `M`, from the walk's table.
    #[cfg(feature = "lint")]
    #[inline]
    pub(crate) fn effects(&self, address: u8, code: Decimal) -> Effects {
        self.words.effects(address, code)
    }

    /// The state of the line [`advance`](Self::advance) last returned; before
    /// the first call, the state before the first line of the walk.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::Distance;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G91\n", Dialect::fanuc_mill())?;
    /// let mut walk = states(&program);
    /// assert_eq!(walk.state().distance(), Distance::Absolute);
    /// walk.advance();
    /// assert_eq!(walk.state().distance(), Distance::Incremental);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }
}

impl<'p> Iterator for States<'p> {
    type Item = (Line<'p>, State);

    fn next(&mut self) -> Option<Self::Item> {
        let line = self.advance()?;
        Some((line, self.state.clone()))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.lines.size_hint()
    }
}

impl FusedIterator for States<'_> {}

impl fmt::Debug for States<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("States")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// The states of every line of `program` (M-3.1).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::state::states;
///
/// let program = Program::new("G0 X1\nS500 M3\nG1 X2 F100\n", Dialect::fanuc_mill())?;
/// let cutting_without_spindle = states(&program).any(|(_, state)| {
///     state.moves() && state.feed().is_some() && state.speed().is_none()
/// });
/// assert!(!cutting_without_spindle);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[must_use]
pub fn states(program: &Program) -> States<'_> {
    let dialect = program.dialect();
    States {
        lines: program.lines(),
        words: Words::of(dialect),
        state: State::initial(dialect),
    }
}

/// The states of the lines `range` of `program`; the first is computed from the
/// state of the line before the range (M-3.1). The range is clamped as by
/// [`Program::lines_in`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::state::states_in;
///
/// let program = Program::new("G0 X1\nG91\nX1\nX1\n", Dialect::fanuc_mill())?;
/// let (line, state) = states_in(&program, 3..4).next().unwrap();
/// assert_eq!(line.index(), 3);
/// assert_eq!(state.position('X').map(|x| x.to_string()).as_deref(), Some("3"));
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[must_use]
pub fn states_in(program: &Program, range: Range<usize>) -> States<'_> {
    let mut walk = states(program);
    walk.lines = program.lines_in(0..range.start);
    while walk.advance().is_some() {}
    walk.lines = program.lines_in(range);
    walk
}

/// The state of any line of a program that changes, without walking from its
/// first line (M-3.2–M-3.6).
///
/// The index keeps snapshots of the state, one every `stride` lines, taken as
/// walks pass them; [`state_at`](Self::state_at) starts from the nearest
/// snapshot at or before the line that the index trusts. After an edit,
/// [`update`](Self::update) keeps the snapshots above it, forgets those inside
/// it and moves those below it; the first walk that reaches a moved snapshot
/// checks it, so that the snapshots after an edit whose effect has ended are
/// kept. An index notices a program it was not used with, or one edited without
/// `update`, and starts over: it never gives a state that a fresh walk would
/// not.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::Distance;
/// use nclex::program::Program;
/// use nclex::state::StateIndex;
///
/// let mut program = Program::new("G0 X1\nG91\nX1\nX1\n", Dialect::fanuc_mill())?;
/// let mut index = StateIndex::new();
/// let x = |state: Option<nclex::state::State>| state?.position('X').map(|x| x.to_string());
/// assert_eq!(x(index.state_at(&program, 3)).as_deref(), Some("3"));
///
/// let change = program.replace_lines(1..2, "G90\n")?;
/// index.update(&change);
/// assert_eq!(x(index.state_at(&program, 3)).as_deref(), Some("1"));
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone)]
pub struct StateIndex {
    stride: NonZeroUsize,
    /// The snapshots, by line; the first, before line 0, is set on first use.
    snapshots: Vec<Snapshot>,
    /// How many snapshots from the first are linked, and so trusted (M-3.3).
    trusted: usize,
    /// The stamp of the program the snapshots are of (M-3.5).
    stamp: Option<u64>,
}

/// The state before a line (M-3.2).
#[derive(Debug, Clone)]
struct Snapshot {
    line: usize,
    state: State,
    /// Whether the state is what applying the lines from the snapshot before
    /// gives (M-3.3).
    linked: bool,
}

impl StateIndex {
    /// The stride of [`new`](Self::new).
    pub const DEFAULT_STRIDE: NonZeroUsize = match NonZeroUsize::new(256) {
        Some(stride) => stride,
        None => NonZeroUsize::MIN,
    };

    /// An index with a snapshot every 256 lines.
    ///
    /// ```
    /// use nclex::state::StateIndex;
    ///
    /// assert_eq!(StateIndex::new().stride().get(), 256);
    /// ```
    #[must_use]
    pub const fn new() -> Self {
        Self::with_stride(Self::DEFAULT_STRIDE)
    }

    /// An index with a snapshot every `stride` lines. A smaller stride makes
    /// [`state_at`](Self::state_at) faster and costs one state of memory per
    /// snapshot.
    ///
    /// ```
    /// use std::num::NonZeroUsize;
    /// use nclex::state::StateIndex;
    ///
    /// let index = StateIndex::with_stride(NonZeroUsize::new(64).unwrap());
    /// assert_eq!(index.stride().get(), 64);
    /// ```
    #[must_use]
    pub const fn with_stride(stride: NonZeroUsize) -> Self {
        Self {
            stride,
            snapshots: Vec::new(),
            trusted: 0,
            stamp: None,
        }
    }

    /// The number of lines between snapshots.
    ///
    /// ```
    /// use nclex::state::StateIndex;
    ///
    /// assert_eq!(StateIndex::default().stride(), StateIndex::DEFAULT_STRIDE);
    /// ```
    #[must_use]
    pub const fn stride(&self) -> NonZeroUsize {
        self.stride
    }

    /// The number of snapshots the index holds; at least 1 (the state before
    /// line 0).
    ///
    /// ```
    /// use std::num::NonZeroUsize;
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::StateIndex;
    ///
    /// let program = Program::new(&"G1 X1\n".repeat(10), Dialect::fanuc_mill())?;
    /// let mut index = StateIndex::with_stride(NonZeroUsize::new(4).unwrap());
    /// assert_eq!(index.snapshot_count(), 1);
    /// index.state_at(&program, 9);
    /// // Snapshots before lines 0, 4 and 8.
    /// assert_eq!(index.snapshot_count(), 3);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn snapshot_count(&self) -> usize {
        self.snapshots.len().max(1)
    }

    /// The state of `line` of `program`, or `None` past its last line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::StateIndex;
    ///
    /// let program = Program::new("T1 M6\nG0 X1\n", Dialect::fanuc_mill())?;
    /// let mut index = StateIndex::new();
    /// assert_eq!(index.state_at(&program, 1).and_then(|s| s.tool()), Some(1));
    /// assert!(index.state_at(&program, 2).is_none());
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn state_at(&mut self, program: &Program, line: usize) -> Option<State> {
        if line >= program.line_count() {
            return None;
        }
        self.serve(program);
        let words = Words::of(program.dialect());
        loop {
            // The last snapshot at or before the line, and the last trusted one.
            let nearest = self
                .snapshots
                .partition_point(|snapshot| snapshot.line <= line)
                .saturating_sub(1);
            let from = nearest.min(self.trusted.saturating_sub(1));
            if from == nearest {
                return Some(self.walk(program, &words, from, line + 1).0);
            }
            // The snapshot after the last trusted one is not linked: check it.
            let end = self.snapshots.get(from + 1)?.line;
            let (state, last) = self.walk(program, &words, from, end);
            self.check(last + 1, state);
        }
    }

    /// Starts over, with the state before line 0 alone, unless the snapshots
    /// are of `program` (M-3.5).
    fn serve(&mut self, program: &Program) {
        if self.stamp != Some(program.stamp()) || self.snapshots.is_empty() {
            self.snapshots.clear();
            self.snapshots.push(Snapshot {
                line: 0,
                state: State::initial(program.dialect()),
                linked: true,
            });
            self.trusted = 1;
            self.stamp = Some(program.stamp());
        }
    }

    /// Applies the lines from snapshot `from`'s line up to `end` to its state,
    /// taking snapshots on the way (M-3.2); gives the state before `end` and
    /// the index of the last snapshot before it. No snapshot lies between
    /// snapshot `from` and `end`, and `from` is trusted.
    fn walk(
        &mut self,
        program: &Program,
        words: &Words<'_>,
        from: usize,
        end: usize,
    ) -> (State, usize) {
        let Some(snapshot) = self.snapshots.get(from) else {
            return (State::initial(program.dialect()), from);
        };
        let (mut state, mut last_line, mut last) = (snapshot.state.clone(), snapshot.line, from);
        for current in program.lines_in(snapshot.line..end) {
            let line = current.index();
            if line - last_line >= self.stride.get() {
                last += 1;
                last_line = line;
                self.snapshots.insert(
                    last,
                    Snapshot {
                        line,
                        state: state.clone(),
                        linked: true,
                    },
                );
                // A linked snapshot inside the trusted ones.
                self.trusted += 1;
            }
            state.apply(current, words);
        }
        (state, last)
    }

    /// Checks snapshot `at`, the first that is not linked, against `state`, the
    /// state a walk from the snapshots before it has there (M-3.3).
    fn check(&mut self, at: usize, state: State) {
        let Some(snapshot) = self.snapshots.get_mut(at) else {
            return;
        };
        snapshot.linked = true;
        self.trusted = at + 1;
        if snapshot.state.is_identical(&state) {
            // The snapshots linked to it are right again.
            while self
                .snapshots
                .get(self.trusted)
                .is_some_and(|snapshot| snapshot.linked)
            {
                self.trusted += 1;
            }
        } else {
            snapshot.state = state;
            if let Some(next) = self.snapshots.get_mut(at + 1) {
                next.linked = false;
            }
        }
    }

    /// The walk of [`states_in`] over the lines `range` of `program`, starting
    /// from the state the index gives for the line before the range rather
    /// than from line 0 (M-3.6).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::StateIndex;
    ///
    /// // From X0, each line moves X by 1.
    /// let text = format!("G90 X0\n{}", "G91 X1\n".repeat(4000));
    /// let program = Program::new(text, Dialect::fanuc_mill())?;
    /// let mut index = StateIndex::new();
    /// // Lines 3000 to 3002; later walks start from the snapshots this one takes.
    /// let ends: Vec<_> = index
    ///     .states_in(&program, 3000..3003)
    ///     .map(|(line, state)| (line.index(), state.position('X').map(|x| x.to_string())))
    ///     .collect();
    /// assert_eq!(ends[2], (3002, Some("3002".to_owned())));
    /// assert_eq!(ends.len(), 3);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn states_in<'p>(&mut self, program: &'p Program, range: Range<usize>) -> States<'p> {
        let mut walk = states(program);
        let before = range.start.min(program.line_count());
        if let Some(state) = before
            .checked_sub(1)
            .and_then(|line| self.state_at(program, line))
        {
            walk.state = state;
        }
        walk.lines = program.lines_in(range);
        walk
    }

    /// Keeps the snapshots above an edit of the program, forgets those inside
    /// it and moves those below it (M-3.3). A change that does not follow the
    /// last one the index knows makes it forget every snapshot (M-3.5).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::StateIndex;
    ///
    /// let mut program = Program::new("T1 M6\nG0 X1\n", Dialect::fanuc_mill())?;
    /// let mut index = StateIndex::new();
    /// index.state_at(&program, 1);
    /// let change = program.replace_lines(0..1, "T7 M6\n")?;
    /// index.update(&change);
    /// assert_eq!(index.state_at(&program, 1).and_then(|s| s.tool()), Some(7));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn update(&mut self, change: &Change) {
        if self.stamp != Some(change.before()) {
            // Not the next edit of the program the snapshots are of.
            self.snapshots.clear();
            self.trusted = 0;
            self.stamp = None;
            return;
        }
        self.stamp = Some(change.after());
        let (old, new) = (change.old_lines(), change.new_lines());
        let kept = self
            .snapshots
            .partition_point(|snapshot| snapshot.line <= old.start);
        let inside = self
            .snapshots
            .partition_point(|snapshot| snapshot.line < old.end)
            .max(kept);
        self.snapshots.drain(kept..inside);
        for snapshot in self.snapshots.get_mut(kept..).unwrap_or_default() {
            snapshot.line = snapshot.line - old.end + new.end;
        }
        if let Some(first) = self.snapshots.get_mut(kept) {
            first.linked = false;
        }
        self.trusted = self.trusted.min(kept);
    }

    /// Forgets the snapshots that depend on `line` or a later line: those after
    /// `line`.
    ///
    /// After an edit of the program, call [`update`](Self::update) instead: an
    /// edit gives the program a new stamp, and an index asked about it without
    /// having been given the change starts over, whatever it was told to forget
    /// (M-3.5).
    ///
    /// ```
    /// use std::num::NonZeroUsize;
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::StateIndex;
    ///
    /// let program = Program::new(&"G1 X1\n".repeat(10), Dialect::fanuc_mill())?;
    /// let mut index = StateIndex::with_stride(NonZeroUsize::new(4).unwrap());
    /// index.state_at(&program, 9);
    /// // The snapshot before line 8 depends on line 5; the one before line 4
    /// // does not.
    /// index.invalidate(5);
    /// assert_eq!(index.snapshot_count(), 2);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn invalidate(&mut self, line: usize) {
        let kept = self
            .snapshots
            .partition_point(|snapshot| snapshot.line <= line);
        self.snapshots.truncate(kept);
        self.trusted = self.trusted.min(kept);
    }
}

impl Default for StateIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{State, StateIndex, Words, bit, integer, number, slot};
    use crate::dialect::{Code, Dialect, WordRole};
    use crate::lex::{LineKind, TokenKind, Value};
    use crate::modal::{Distance, Effect, Motion};
    use crate::number::Decimal;
    use crate::program::{Line, Program};
    use proptest::prelude::*;

    /// The rules of M-2.3 to M-2.7 and M-2.9 over decoded tokens: the walk
    /// before it read packed tokens.
    pub(super) fn apply_reference(state: &mut State, line: Line<'_>, words: &Words<'_>) {
        state.axes.moved = 0;
        state.moves = false;
        let kind = line.facts().kind();
        if matches!(kind, LineKind::Blank | LineKind::Comment | LineKind::Header) {
            return;
        }
        let mut axis_words = None;
        let mut has_axis_word = false;
        let speed_mode = state.speed_mode;
        let mut limit = false;
        let mut speeds = alloc::vec::Vec::new();
        for token in line.tokens() {
            let TokenKind::Word { address, value } = token.kind() else {
                continue;
            };
            let Ok(address) = u8::try_from(address) else {
                continue;
            };
            let letter = char::from(address);
            if words.dialect.is_axis(letter) || words.dialect.incremental_axis(letter).is_some() {
                has_axis_word = true;
            } else if address == b'G' || address == b'M' {
                if let Value::Number(code) = value {
                    let entry = words.dialect.code(char::from(address), code);
                    for effect in entry.into_iter().flat_map(Code::effects) {
                        if matches!(
                            effect,
                            Effect::ReferenceReturn
                                | Effect::NoMove
                                | Effect::Call
                                | Effect::SetPosition
                        ) {
                            axis_words = Some(effect);
                        }
                        limit |= effect == Effect::SpeedLimit;
                        if let Effect::AxisClamp(on) = effect {
                            clamp_reference(state, words.dialect, address, code, on);
                        }
                        state.take(effect);
                    }
                }
            } else if address == words.block {
                // The block number has no effect.
            } else if address == words.tool {
                let value = integer(value);
                if let Some(digits) = words.dialect.tool_offset_digits() {
                    let divisor = 10_i64.pow(u32::from(digits));
                    let value = value.filter(|&value| value >= 0);
                    state.tool = value.map(|value| value / divisor);
                    state.radius_offset = value.map(|value| value % divisor);
                    state.length_offset = state.radius_offset;
                } else {
                    state.tool = value;
                }
            } else if address == words.radius_offset {
                state.radius_offset = integer(value);
            } else if address == words.length_offset {
                state.length_offset = integer(value);
            } else if address == words.feed {
                state.feed = number(value);
            } else if address == words.speed {
                speeds.push(value);
            }
        }
        let set = !speeds.is_empty();
        for value in speeds {
            if limit {
                state.speed_limit = number(value);
            } else {
                state.speed = number(value);
            }
        }
        if state.speed_mode != speed_mode && (!set || limit) {
            state.speed = None;
        }
        let unclear = axis_words.is_none() && has_unknown_g_alone(line, words.dialect);
        if let (false, None, Some(Motion::Cycle(code))) = (unclear, axis_words, state.motion) {
            axis_words = words.dialect.effects('G', code).iter().find(|effect| {
                matches!(
                    effect,
                    Effect::ReferenceReturn | Effect::NoMove | Effect::Call | Effect::SetPosition
                )
            });
        }
        if axis_words == Some(Effect::Call) {
            for axis in words.dialect.axes() {
                state.axes.set(slot(axis).unwrap(), None);
            }
            state.clamp_known = 0;
            state.clamped = 0;
        } else if unclear {
            forget_named_axes(state, line, words.dialect);
        } else if has_axis_word && axis_words != Some(Effect::NoMove) {
            move_axes_reference(state, line, words.dialect, axis_words);
        }
        state.moves = kind == LineKind::Motion
            && state.motion.is_some()
            && (axis_words.is_none() || axis_words == Some(Effect::ReferenceReturn));
    }

    /// Makes every axis that has a word in the line unknown (M-2.6).
    fn forget_named_axes(state: &mut State, line: Line<'_>, dialect: &Dialect) {
        for token in line.tokens() {
            if let TokenKind::Word { address, .. } = token.kind() {
                let axis = dialect.incremental_axis(address);
                let axis = axis.or_else(|| dialect.is_axis(address).then_some(address));
                if let Some(slot) = axis.and_then(slot) {
                    state.axes.set(slot, None);
                }
            }
        }
    }

    /// Whether the line has a `G` code that is not in the dialect's complete
    /// table and no code that sets a motion mode (M-2.6).
    fn has_unknown_g_alone(line: Line<'_>, dialect: &Dialect) -> bool {
        let codes: alloc::vec::Vec<_> = line
            .tokens()
            .filter_map(|token| match token.kind() {
                TokenKind::Word {
                    address: address @ ('G' | 'M'),
                    value: Value::Number(code),
                } => Some((address, dialect.code(address, code))),
                _ => None,
            })
            .collect();
        dialect.has_complete_table('G')
            && codes
                .iter()
                .any(|&(address, code)| address == 'G' && code.is_none())
            && !codes.iter().any(|(_, code)| {
                code.is_some_and(|code| {
                    let mut effects = code.effects().iter();
                    effects.any(|effect| matches!(effect, Effect::Motion(_)))
                })
            })
    }

    /// Clamps (`on`) or unclamps the clamp axes of the code (M-2.9).
    fn clamp_reference(state: &mut State, dialect: &Dialect, address: u8, code: Decimal, on: bool) {
        let entry = dialect.code(char::from(address), code).unwrap();
        for axis in entry.clamp_axes() {
            let bit = bit(slot(axis).unwrap());
            state.clamp_known |= bit;
            if on {
                state.clamped |= bit;
            } else {
                state.clamped &= !bit;
            }
        }
    }

    fn move_axes_reference(
        state: &mut State,
        line: Line<'_>,
        dialect: &Dialect,
        axis_words: Option<Effect>,
    ) {
        for token in line.tokens() {
            let TokenKind::Word { address, value } = token.kind() else {
                continue;
            };
            let (axis, by_address) = match dialect.incremental_axis(address) {
                Some(axis) => (axis, true),
                None if dialect.is_axis(address) => (address, false),
                None => continue,
            };
            let Some(slot) = slot(axis) else {
                continue;
            };
            let end = match value {
                _ if axis_words == Some(Effect::ReferenceReturn) => None,
                Value::Number(value) if by_address => state
                    .axes
                    .end(slot)
                    .and_then(|previous| previous.checked_add(value)),
                Value::Number(value) if axis_words == Some(Effect::SetPosition) => Some(value),
                Value::Number(value) => match state.distance {
                    Distance::Absolute => Some(value),
                    Distance::Incremental => state
                        .axes
                        .end(slot)
                        .and_then(|previous| previous.checked_add(value)),
                },
                _ => None,
            };
            state.axes.set(slot, end);
        }
    }

    /// Words of every kind the walk reads, and tokens it must step over.
    fn programs() -> impl Strategy<Value = String> {
        let word = prop::sample::select(vec![
            "G0",
            "G1",
            "G2",
            "G3",
            "G17",
            "G18",
            "G28",
            "G4",
            "G10",
            "G52",
            "G65",
            "G92",
            "G50",
            "G70",
            "G71",
            "G80",
            "G81",
            "G90",
            "G91",
            "G94",
            "G99",
            "G20",
            "G54.1",
            "G51.1",
            "G05.10",
            "G70000",
            "G120",
            "G-1",
            "M10.5",
            "G#1",
            "M3",
            "M5",
            "M8",
            "M9",
            "M30",
            "T3",
            "T1.5",
            "T#2",
            "D4",
            "H5",
            "F100",
            "F#3",
            "S1200",
            "S#4",
            "S12345678901234567890",
            "G96",
            "G97",
            "T0303",
            "T-12",
            "X1",
            "X-2.5",
            "Y0.25",
            "Z#1",
            "A90",
            "B5",
            "B0",
            "M10",
            "M11",
            "M12",
            "U1",
            "W2",
            "V-3",
            "X12345678901234567890",
            "N10",
            "O1000",
            "I1",
            "R2",
            "(c)",
            ";c",
            "%",
            "/",
            "/2",
            "#1=2",
            "IF",
            "@",
            " ",
            "x3",
            "g1",
        ]);
        let line = prop::collection::vec(word, 0..6).prop_map(|words| words.join(" "));
        prop::collection::vec(line, 1..40).prop_map(|lines| lines.join("\n"))
    }

    fn dialects() -> impl Strategy<Value = Dialect> {
        prop::sample::select(vec![
            Dialect::fanuc_mill(),
            Dialect::fanuc_turn(),
            Dialect::siemens_iso(),
            Dialect::generic_iso(),
            Dialect::haas_mill(),
            Dialect::fanuc_mill()
                .with_address(WordRole::Feed, 'E')
                .unwrap()
                .with_axes("XYZUV".chars())
                .unwrap(),
            Dialect::fanuc_turn().with_tool_offset_digits(2).unwrap(),
            clamping(),
            beyond_whole_codes(),
            Dialect::fanuc_mill()
                .with_complete_table('G', false)
                .unwrap(),
        ])
    }

    /// `fanuc-mill` with effects on codes with a fraction and above 65535
    /// (D-1.3).
    fn beyond_whole_codes() -> Dialect {
        let one = |effect| Code::new().with_effect(effect).unwrap();
        let clamp = one(Effect::AxisClamp(true)).with_clamp_axes(['B']).unwrap();
        [
            ('G', 511, 1, one(Effect::NoMove)),
            ('G', 51, 1, one(Effect::Motion(Motion::Linear))),
            ('G', 70_000, 0, one(Effect::Call)),
            ('M', 105, 1, clamp),
        ]
        .into_iter()
        .fold(
            Dialect::fanuc_mill(),
            |dialect, (address, code, scale, entry)| {
                let code = Decimal::from_valid_parts(code, scale);
                dialect.with_code(address, code, entry).unwrap()
            },
        )
    }

    /// `fanuc-mill` whose `M10` clamps `A` and `B`, `M11` unclamps `B` and
    /// `M12` unclamps `A` and stops the spindle.
    fn clamping() -> Dialect {
        let clamp = |on, axes: &str| {
            Code::new()
                .with_effect(Effect::AxisClamp(on))
                .unwrap()
                .with_clamp_axes(axes.chars())
                .unwrap()
        };
        let m12 = clamp(false, "A")
            .with_effect(Effect::Spindle(crate::modal::Spindle::Stopped))
            .unwrap();
        Dialect::fanuc_mill()
            .with_code('M', Decimal::from_valid_parts(10, 0), clamp(true, "BA"))
            .unwrap()
            .with_code('M', Decimal::from_valid_parts(11, 0), clamp(false, "B"))
            .unwrap()
            .with_code('M', Decimal::from_valid_parts(12, 0), m12)
            .unwrap()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        /// The walk over packed tokens gives the state of the reference rules
        /// at every line, and the same line kinds as the line facts.
        #[test]
        fn the_packed_walk_agrees_with_the_reference(text in programs(), dialect in dialects()) {
            let program = Program::new(text.as_str(), dialect).unwrap();
            let words = Words::of(program.dialect());
            let mut fast = State::initial(program.dialect());
            let mut reference = fast.clone();
            for line in program.lines() {
                prop_assert_eq!(line.kind(), line.facts().kind(), "{:?}", line.content());
                fast.apply(line, &words);
                apply_reference(&mut reference, line, &words);
                prop_assert_eq!(&fast, &reference, "line {:?}", line.content());
                // The moved mask finds the same other axes as a scan of the
                // dialect's axes.
                let scanned = program
                    .dialect()
                    .axes()
                    .filter(|axis| !matches!(axis, 'X'..='Z'))
                    .any(|axis| match (fast.start(axis), fast.position(axis)) {
                        (None, None) => false,
                        (Some(start), Some(end)) => start != end,
                        _ => true,
                    });
                prop_assert_eq!(fast.moves_other_axis(), scanned, "line {:?}", line.content());
            }
        }
    }

    fn stride(n: usize) -> core::num::NonZeroUsize {
        core::num::NonZeroUsize::new(n).unwrap()
    }

    /// The lines of the snapshots, and whether each is linked.
    fn snapshots(index: &StateIndex) -> Vec<(usize, bool)> {
        index.snapshots.iter().map(|s| (s.line, s.linked)).collect()
    }

    #[test]
    fn an_edit_whose_effect_ends_keeps_every_snapshot_after_it() {
        let mut program = Program::new("G1 X1 F100\n".repeat(1000), Dialect::fanuc_mill()).unwrap();
        let mut index = StateIndex::with_stride(stride(100));
        index.state_at(&program, 999);
        let change = program.replace_lines(10..11, "G1 X1 F250\n").unwrap();
        index.update(&change);
        assert_eq!(index.trusted, 1);
        assert!(!index.snapshots[1].linked);
        // A state below the first moved snapshot checks it: it holds, and so do
        // all the snapshots after it, without walking to them.
        index.state_at(&program, 150);
        assert_eq!(index.trusted, 10);
        assert!(snapshots(&index).iter().all(|&(_, linked)| linked));
    }

    #[test]
    fn an_edit_whose_effect_lasts_replaces_the_snapshots_a_walk_reaches() {
        // From X0, each line moves X by 1; line 10 moves it by 2 from now on.
        let text = format!("G90 X0\n{}", "G91 X1\n".repeat(999));
        let mut program = Program::new(text, Dialect::fanuc_mill()).unwrap();
        let mut index = StateIndex::with_stride(stride(100));
        index.state_at(&program, 999);
        let change = program.replace_lines(10..11, "G91 X2\n").unwrap();
        index.update(&change);
        index.state_at(&program, 250);
        // The snapshots before lines 100 and 200 were replaced; the one before
        // line 300 waits for a walk to reach it.
        assert_eq!(index.trusted, 3);
        assert_eq!(
            snapshots(&index)[..4],
            [(0, true), (100, true), (200, true), (300, false)]
        );
        let x = index.snapshots[2].state.axes.end(super::slot('X').unwrap());
        assert_eq!(x.map(|x| x.to_string()).as_deref(), Some("200"));
    }

    #[test]
    fn snapshots_move_with_the_lines_below_an_edit() {
        let mut program = Program::new("G1 X1\n".repeat(1000), Dialect::fanuc_mill()).unwrap();
        let mut index = StateIndex::with_stride(stride(100));
        index.state_at(&program, 999);
        let change = program.replace_lines(150..250, "G1 X1\n").unwrap();
        index.update(&change);
        let lines: Vec<_> = snapshots(&index).iter().map(|&(line, _)| line).collect();
        // The one before line 200 was inside the edit; those from line 300 on
        // move up by 99.
        assert_eq!(lines, [0, 100, 201, 301, 401, 501, 601, 701, 801]);
        assert_eq!(snapshots(&index)[2], (201, false));
    }
}
