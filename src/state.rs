//! The modal state of a program at every line (feature `sim`).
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

use crate::dialect::{Dialect, Effects, WordRole};
use crate::lex::{LineKind, Value};
use crate::modal::{
    Compensation, Distance, Effect, FeedMode, LengthCompensation, Motion, Plane, Spindle, Units,
};
use crate::number::Decimal;
use crate::program::{Change, Line, LineTokens, Lines, Program, SeeTokens};

/// The modal state of one line (M-2.1): the values in effect for the line, and
/// the position of each axis at its start and end.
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
/// assert_eq!(state.units(), Some(Units::Millimetre));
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
    units: Option<Units>,
    feed_mode: FeedMode,
    tool: Option<i64>,
    radius_offset: Option<i64>,
    length_offset: Option<i64>,
    feed: Option<Decimal>,
    speed: Option<Decimal>,
    spindle: Spindle,
    coolant: bool,
    moves: bool,
    axes: Axes,
}

impl State {
    /// The state before the first line of a program (M-2.2).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::{Distance, Plane};
    /// use nclex::state::State;
    ///
    /// let state = State::initial(&Dialect::fanuc_mill());
    /// assert_eq!((state.plane(), state.distance()), (Plane::XY, Distance::Absolute));
    /// assert_eq!(state.position('X'), None);
    /// ```
    #[must_use]
    pub fn initial(dialect: &Dialect) -> Self {
        let plane = dialect
            .effects('G', 17)
            .iter()
            .find_map(|effect| match effect {
                Effect::Plane(plane) => Some(plane),
                _ => None,
            })
            .unwrap_or(Plane::XY);
        Self {
            motion: None,
            plane,
            distance: Distance::Absolute,
            compensation: Compensation::Off,
            length_compensation: LengthCompensation::Off,
            units: None,
            feed_mode: FeedMode::PerMinute,
            tool: None,
            radius_offset: None,
            length_offset: None,
            feed: None,
            speed: None,
            spindle: Spindle::Stopped,
            coolant: false,
            moves: false,
            axes: Axes::UNKNOWN,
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

    /// The units, once the program has set them.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::Units;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G0 X1\nG20\n", Dialect::fanuc_mill())?;
    /// let units: Vec<_> = states(&program).map(|(_, state)| state.units()).collect();
    /// assert_eq!(units, [None, Some(Units::Inch)]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn units(&self) -> Option<Units> {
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

    /// The feed rate, if known.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("G1 X10 F250.5\nX20", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.feed().map(|f| f.to_string()).as_deref(), Some("250.5"));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn feed(&self) -> Option<Decimal> {
        self.feed
    }

    /// The spindle speed, if known.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::state::states;
    ///
    /// let program = Program::new("S8000 M3", Dialect::fanuc_mill())?;
    /// let (_, state) = states(&program).last().unwrap();
    /// assert_eq!(state.speed().map(|s| s.to_string()).as_deref(), Some("8000"));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn speed(&self) -> Option<Decimal> {
        self.speed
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
        if matches!(kind, LineKind::Blank | LineKind::Comment | LineKind::Header) {
            return kind;
        }
        let mut reference_return = false;
        let mut has_axis_word = false;
        let mut pass = tokens.clone();
        while let Some((address, value)) = pass.next_word_value() {
            let Ok(address) = u8::try_from(address) else {
                continue;
            };
            if words.is_axis(address) {
                has_axis_word = true;
            } else if address == b'G' || address == b'M' {
                if let Some(code) = code(value) {
                    for effect in words.effects(address, code) {
                        reference_return |= effect == Effect::ReferenceReturn;
                        self.take(effect);
                    }
                }
            } else if address == words.block {
                // The block number has no effect.
            } else if address == words.tool {
                self.tool = integer(value);
            } else if address == words.radius_offset {
                self.radius_offset = integer(value);
            } else if address == words.length_offset {
                self.length_offset = integer(value);
            } else if address == words.feed {
                self.feed = number(value, self.feed);
            } else if address == words.speed {
                self.speed = number(value, self.speed);
            }
        }
        if has_axis_word {
            self.move_axes(tokens, words, reference_return);
        }
        self.moves = kind == LineKind::Motion && self.motion.is_some();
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
            Effect::Units(units) => self.units = Some(units),
            Effect::FeedMode(mode) => self.feed_mode = mode,
            Effect::Spindle(spindle) => self.spindle = spindle,
            Effect::Coolant(on) => self.coolant = on,
            // The reference return moves the axes (M-2.6); lint reads the
            // others (D-1.4). None changes a mode.
            Effect::ReferenceReturn | Effect::ToolChange | Effect::ProgramEnd => {}
        }
    }

    /// Moves the axes of the line's axis words, in order (M-2.6).
    fn move_axes(&mut self, mut tokens: LineTokens<'_>, words: &Words<'_>, reference_return: bool) {
        while let Some((address, value)) = tokens.next_word_value() {
            let Some(slot) = u8::try_from(address)
                .ok()
                .filter(|&address| words.is_axis(address))
                .and_then(|_| slot(address))
            else {
                continue;
            };
            self.move_axis(slot, value, reference_return);
        }
    }

    /// Moves one axis by one word (M-2.6).
    fn move_axis(&mut self, slot: usize, value: Value<'_>, reference_return: bool) {
        let end = match value {
            _ if reference_return => None,
            Value::Number(value) => match self.distance {
                Distance::Absolute => Some(value),
                Distance::Incremental => self
                    .axes
                    .end(slot)
                    .and_then(|previous| previous.checked_add(value)),
            },
            _ => None,
        };
        self.axes.set(slot, end);
    }
}

impl PartialEq for State {
    /// States are equal when every value and every axis position is.
    fn eq(&self, other: &Self) -> bool {
        self.motion == other.motion
            && self.plane == other.plane
            && self.distance == other.distance
            && self.compensation == other.compensation
            && self.length_compensation == other.length_compensation
            && self.units == other.units
            && self.feed_mode == other.feed_mode
            && self.tool == other.tool
            && self.radius_offset == other.radius_offset
            && self.length_offset == other.length_offset
            && self.feed == other.feed
            && self.speed == other.speed
            && self.spindle == other.spindle
            && self.coolant == other.coolant
            && self.moves == other.moves
            && (0..AXES).all(|slot| {
                self.axes.start(slot) == other.axes.start(slot)
                    && self.axes.end(slot) == other.axes.end(slot)
            })
    }
}

impl Eq for State {}

impl fmt::Debug for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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
        f.debug_struct("State")
            .field("motion", &self.motion)
            .field("plane", &self.plane)
            .field("distance", &self.distance)
            .field("compensation", &self.compensation)
            .field("length_compensation", &self.length_compensation)
            .field("units", &self.units)
            .field("feed_mode", &self.feed_mode)
            .field("tool", &self.tool)
            .field("radius_offset", &self.radius_offset)
            .field("length_offset", &self.length_offset)
            .field("feed", &self.feed)
            .field("speed", &self.speed)
            .field("spindle", &self.spindle)
            .field("coolant", &self.coolant)
            .field("moves", &self.moves)
            .field("positions", &Positions(&self.axes))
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

/// The number of a G or M code: an integer that fits 16 bits.
fn code(value: Value<'_>) -> Option<u16> {
    match value {
        Value::Number(value) => value.to_i64().and_then(|n| u16::try_from(n).ok()),
        _ => None,
    }
}

/// The value of a tool or offset word: an integer, or unknown.
fn integer(value: Value<'_>) -> Option<i64> {
    match value {
        Value::Number(value) => value.to_i64(),
        _ => None,
    }
}

/// The value of a feed or speed word: a number sets it, an expression leaves it,
/// a number out of range makes it unknown.
fn number(value: Value<'_>, previous: Option<Decimal>) -> Option<Decimal> {
    match value {
        Value::Number(value) => Some(value),
        Value::Expression(_) => previous,
        _ => None,
    }
}

/// The word addresses of a dialect, as bytes.
struct Words<'p> {
    dialect: &'p Dialect,
    /// The dialect's axes, bit `n` for the letter `A + n`.
    axes: u32,
    block: u8,
    tool: u8,
    radius_offset: u8,
    length_offset: u8,
    feed: u8,
    speed: u8,
    /// For `G0`–`G127` then `M0`–`M127`: 1 + the row of the code in the
    /// dialect's tables, or 0 for a code without effects; one load instead of
    /// a search per code word.
    effect_rows: [u16; 2 * INDEXED_CODES as usize],
}

/// The G and M codes below this have their row in [`Words`].
const INDEXED_CODES: u16 = 128;

impl<'p> Words<'p> {
    /// The effects of the code `address``code`, `address` being `G` or `M`.
    #[inline]
    fn effects(&self, address: u8, code: u16) -> Effects {
        if code >= INDEXED_CODES {
            return self.dialect.effects(char::from(address), code);
        }
        let slot = usize::from(code)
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

    /// Whether the upper-case letter `address` is an axis of the dialect.
    #[inline]
    const fn is_axis(&self, address: u8) -> bool {
        address.is_ascii_uppercase() && self.axes & (1 << (address - b'A')) != 0
    }

    fn of(dialect: &'p Dialect) -> Self {
        let byte = |c: char| u8::try_from(c).unwrap_or(0);
        let axes = dialect
            .axes()
            .filter_map(slot)
            .fold(0, |mask, slot| mask | (1 << slot));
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
            effect_rows,
            block: byte(dialect.block_address()),
            tool: byte(dialect.address(WordRole::Tool)),
            radius_offset: byte(dialect.address(WordRole::RadiusOffset)),
            length_offset: byte(dialect.address(WordRole::LengthOffset)),
            feed: byte(dialect.address(WordRole::Feed)),
            speed: byte(dialect.address(WordRole::Speed)),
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
    pub(crate) fn effects(&self, address: u8, code: u16) -> Effects {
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
/// first line (M-3.2, M-3.3).
///
/// The index keeps a snapshot of the state every `stride` lines, taken as walks
/// pass them; [`state_at`](Self::state_at) starts from the nearest snapshot at or
/// before the line, so it applies at most `stride` lines. After an edit,
/// [`update`](Self::update) forgets the snapshots below the first changed line,
/// and only those. An index belongs to one program: pass the same program to
/// every call, and tell it about every edit.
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
    /// `snapshots[k]` is the state before line `k × stride`; the first is the
    /// initial state, set on first use.
    snapshots: Vec<State>,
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
        let stride = self.stride.get();
        if self.snapshots.is_empty() {
            self.snapshots.push(State::initial(program.dialect()));
        }
        let k = (line / stride).min(self.snapshots.len() - 1);
        let mut state = self.snapshots.get(k)?.clone();
        let words = Words::of(program.dialect());
        let mut next = k * stride;
        for current in program.lines_in(next..line + 1) {
            state.apply(current, &words);
            next += 1;
            // Only snapshots the walk goes past, before a line it applies.
            if next <= line && next % stride == 0 && next / stride == self.snapshots.len() {
                self.snapshots.push(state.clone());
            }
        }
        Some(state)
    }

    /// Forgets what an edit of the program changed (M-3.3).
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
        self.invalidate(change.old_lines().start);
    }

    /// Forgets the snapshots that depend on `line` or a later line: those after
    /// `line`.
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
    /// // Line 5 changed elsewhere: the snapshot before line 8 depends on it.
    /// index.invalidate(5);
    /// assert_eq!(index.snapshot_count(), 2);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn invalidate(&mut self, line: usize) {
        self.snapshots.truncate(line / self.stride + 1);
    }
}

impl Default for StateIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{State, Words, code, integer, number, slot};
    use crate::dialect::{Dialect, WordRole};
    use crate::lex::{LineKind, TokenKind, Value};
    use crate::modal::{Distance, Effect};
    use crate::program::{Line, Program};
    use proptest::prelude::*;

    /// The rules of M-2.3 to M-2.7 over decoded tokens: the walk before it
    /// read packed tokens.
    pub(super) fn apply_reference(state: &mut State, line: Line<'_>, words: &Words<'_>) {
        state.axes.moved = 0;
        state.moves = false;
        let kind = line.facts().kind();
        if matches!(kind, LineKind::Blank | LineKind::Comment | LineKind::Header) {
            return;
        }
        let mut reference_return = false;
        let mut has_axis_word = false;
        for token in line.tokens() {
            let TokenKind::Word { address, value } = token.kind() else {
                continue;
            };
            let Ok(address) = u8::try_from(address) else {
                continue;
            };
            if words.dialect.is_axis(char::from(address)) {
                has_axis_word = true;
            } else if address == b'G' || address == b'M' {
                if let Some(code) = code(value) {
                    for effect in words.dialect.effects(char::from(address), code) {
                        reference_return |= effect == Effect::ReferenceReturn;
                        state.take(effect);
                    }
                }
            } else if address == words.block {
                // The block number has no effect.
            } else if address == words.tool {
                state.tool = integer(value);
            } else if address == words.radius_offset {
                state.radius_offset = integer(value);
            } else if address == words.length_offset {
                state.length_offset = integer(value);
            } else if address == words.feed {
                state.feed = number(value, state.feed);
            } else if address == words.speed {
                state.speed = number(value, state.speed);
            }
        }
        if has_axis_word {
            move_axes_reference(state, line, words.dialect, reference_return);
        }
        state.moves = kind == LineKind::Motion && state.motion.is_some();
    }

    fn move_axes_reference(
        state: &mut State,
        line: Line<'_>,
        dialect: &Dialect,
        reference_return: bool,
    ) {
        for token in line.tokens() {
            let TokenKind::Word { address, value } = token.kind() else {
                continue;
            };
            if !dialect.is_axis(address) {
                continue;
            }
            let Some(slot) = slot(address) else {
                continue;
            };
            let end = match value {
                _ if reference_return => None,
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
            "G80",
            "G81",
            "G90",
            "G91",
            "G20",
            "G54.1",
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
            "S12345678901234567890",
            "X1",
            "X-2.5",
            "Y0.25",
            "Z#1",
            "A90",
            "U1",
            "W2",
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
        ])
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
            }
        }
    }
}
