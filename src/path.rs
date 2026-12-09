//! Path lengths of a program (feature `sim`).
//!
//! Each motion line is measured from its modal state: rapid and linear moves as
//! straight lines, arcs along the circle (helical arcs included). Lines whose
//! geometry the state cannot resolve, such as the first move from an unknown
//! position or a canned cycle, are counted with a [`Reason`] instead. This is
//! geometry only, not a cycle time. The rules are section 4 of the
//! [state specification].
//!
//! Straight lengths and radii are exact until the final rounding. Arc centres
//! from `R` and sweep angles use `f64`, with the same operations in the same
//! order as the reference implementation and `atan2` from the `libm` crate, so
//! the results are the same on every platform.
//!
//! ```
//! use nclex::dialect::Dialect;
//! use nclex::path::{Measure, path_lengths, segments};
//! use nclex::program::Program;
//!
//! let program = Program::new("G0 X0 Y0 Z0\nG1 X30 Y40\nG2 X50 Y60 R20\n", Dialect::fanuc_mill())?;
//! let lines: Vec<_> = segments(&program, 3).map(|(_, measure)| measure).collect();
//! assert_eq!(lines[1], Measure::Linear("50".parse()?));
//! assert_eq!(lines[2], Measure::Arc("31.416".parse()?));
//!
//! let path = path_lengths(&program, 3);
//! assert_eq!(path.cutting().to_string(), "81.416");
//! assert_eq!((path.measured(), path.unmeasured()), (2, 1));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [state specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/state.md

use core::f64::consts::TAU;
use core::fmt;
use core::iter::FusedIterator;

use crate::dialect::Dialect;
use crate::lex::Value;
use crate::modal::Motion;
use crate::number::{Decimal, MAX_DIGITS, StackText, exact_f64};
use crate::program::{Line, Program};
use crate::state::{State, States, states};

/// Zero, with no decimals.
const ZERO: Decimal = Decimal::from_valid_parts(0, 0);

/// What a motion line contributes to the path (M-4.1).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::path::{Measure, Reason, segments};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\nM30\n", Dialect::fanuc_mill())?;
/// let measures: Vec<_> = segments(&program, 3).map(|(_, m)| m).collect();
/// assert_eq!(measures, [
///     Measure::Unmeasured(Reason::Position),
///     Measure::Rapid("10.000".parse()?),
///     Measure::Linear("10.000".parse()?),
/// ]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Measure {
    /// A rapid move, and its length.
    Rapid(Decimal),
    /// A linear move, and its length.
    Linear(Decimal),
    /// An arc, helical or not, and its length.
    Arc(Decimal),
    /// A line that cannot be measured, and why.
    Unmeasured(Reason),
}

impl Measure {
    /// The length, if the line was measured.
    ///
    /// ```
    /// use nclex::path::{Measure, Reason};
    ///
    /// let arc = Measure::Arc("15.708".parse()?);
    /// assert_eq!(arc.length().map(|l| l.to_string()).as_deref(), Some("15.708"));
    /// assert_eq!(Measure::Unmeasured(Reason::Cycle).length(), None);
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
    #[must_use]
    pub const fn length(self) -> Option<Decimal> {
        match self {
            Self::Rapid(length) | Self::Linear(length) | Self::Arc(length) => Some(length),
            Self::Unmeasured(_) => None,
        }
    }
}

/// Why a motion line was not measured (M-4.8).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::path::{Measure, Reason, segments};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X0 Y0\nG2 X10 Y0\nG81 X5 Z-5 R1\n", Dialect::fanuc_mill())?;
/// let reasons: Vec<_> = segments(&program, 3)
///     .filter_map(|(_, m)| match m {
///         Measure::Unmeasured(reason) => Some(reason),
///         _ => None,
///     })
///     .collect();
/// assert_eq!(reasons, [Reason::Position, Reason::Centre, Reason::Cycle]);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Reason {
    /// A canned cycle: its path depends on the cycle (M-4.2).
    Cycle,
    /// An axis is known at only one end of the line, or an axis of the arc's
    /// plane is unknown (M-4.2, M-4.4).
    Position,
    /// The arc has no centre: no centre words, a centre word with an
    /// expression, or an `R` that no circle through the end points has (M-4.5,
    /// M-4.6).
    Centre,
    /// A value, a length or the running total does not fit a decimal of 18
    /// digits (M-4.8, M-4.9).
    Range,
}

/// The measure of `line`, given its state, or `None` if it is not a motion line
/// (M-4.1). `dialect` is the program's; `digits` is the number of decimals of
/// the length, at most 18 (a larger value counts as 18).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::path::{Measure, measure};
/// use nclex::program::Program;
/// use nclex::state::states;
///
/// let program = Program::new("G0 X0 Y0\n(comment)\nG1 X3 Y4 F100\n", Dialect::fanuc_mill())?;
/// let measures: Vec<_> = states(&program)
///     .map(|(line, state)| measure(line, &state, program.dialect(), 2))
///     .collect();
/// assert_eq!(measures[1], None);
/// assert_eq!(measures[2], Some(Measure::Linear("5.00".parse()?)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn measure(line: Line<'_>, state: &State, dialect: &Dialect, digits: u8) -> Option<Measure> {
    if !state.moves() {
        return None;
    }
    let digits = digits.min(MAX_DIGITS);
    let measure = match state.motion()? {
        Motion::Cycle(_) => Measure::Unmeasured(Reason::Cycle),
        motion => match measure_move(motion, line, state, dialect, digits) {
            Ok(measure) => measure,
            Err(reason) => Measure::Unmeasured(reason),
        },
    };
    Some(measure)
}

/// The motion lines of `program` and their measures, in order (M-4.1).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::path::segments;
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X0 Y0\n(comment)\nG1 X3 Y4 F100\nM30\n", Dialect::fanuc_mill())?;
/// let motion_lines: Vec<_> = segments(&program, 3).map(|(line, _)| line.index()).collect();
/// assert_eq!(motion_lines, [0, 2]);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[must_use]
pub fn segments(program: &Program, digits: u8) -> Segments<'_> {
    Segments {
        walk: states(program),
        dialect: program.dialect(),
        digits,
    }
}

/// The motion lines of a program and their measures; see [`segments`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::path::{Measure, segments};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X0 Y0\nG1 X3 Y4 F100\nG1 X6 Y8\n", Dialect::fanuc_mill())?;
/// let longest = segments(&program, 3)
///     .filter_map(|(line, m)| Some((m.length()?, line.index())))
///     .max();
/// assert_eq!(longest.map(|(_, index)| index), Some(2));
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
pub struct Segments<'p> {
    walk: States<'p>,
    dialect: &'p Dialect,
    digits: u8,
}

impl<'p> Iterator for Segments<'p> {
    type Item = (Line<'p>, Measure);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let line = self.walk.advance()?;
            if let Some(measure) = measure(line, self.walk.state(), self.dialect, self.digits) {
                return Some((line, measure));
            }
        }
    }
}

impl FusedIterator for Segments<'_> {}

impl fmt::Debug for Segments<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Segments")
            .field("digits", &self.digits)
            .finish_non_exhaustive()
    }
}

/// The path lengths of a program (M-4.9): the sums of its rapid, linear and arc
/// lengths, and the counts of measured and unmeasured motion lines.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::path::{PathLengths, segments};
/// use nclex::program::Program;
///
/// // The sums of one program region, here the lines from 1 on.
/// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\n", Dialect::fanuc_mill())?;
/// let mut region = PathLengths::new(3);
/// for (_, measure) in segments(&program, 3).filter(|(line, _)| line.index() >= 1) {
///     region.add(measure);
/// }
/// assert_eq!(region.total().to_string(), "20.000");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PathLengths {
    rapid: Decimal,
    linear: Decimal,
    arc: Decimal,
    cutting: Decimal,
    total: Decimal,
    measured: usize,
    unmeasured: usize,
}

impl PathLengths {
    /// Empty sums, with `digits` decimals (at most 18).
    ///
    /// ```
    /// use nclex::path::PathLengths;
    ///
    /// let empty = PathLengths::new(2);
    /// assert_eq!(empty.total().to_string(), "0.00");
    /// assert_eq!(empty.measured(), 0);
    /// ```
    #[must_use]
    pub fn new(digits: u8) -> Self {
        let zero = Decimal::from_valid_parts(0, digits.min(MAX_DIGITS));
        Self {
            rapid: zero,
            linear: zero,
            arc: zero,
            cutting: zero,
            total: zero,
            measured: 0,
            unmeasured: 0,
        }
    }

    /// Adds the measure of one motion line. A length that would make the total
    /// exceed 18 digits is not added; the line counts as unmeasured.
    ///
    /// ```
    /// use nclex::path::{Measure, PathLengths, Reason};
    ///
    /// let mut path = PathLengths::new(3);
    /// path.add(Measure::Linear("12.5".parse()?));
    /// path.add(Measure::Unmeasured(Reason::Cycle));
    /// assert_eq!(path.linear().to_string(), "12.500");
    /// assert_eq!((path.measured(), path.unmeasured()), (1, 1));
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
    pub fn add(&mut self, measure: Measure) {
        let added = measure
            .length()
            .and_then(|length| self.with(measure, length));
        match added {
            Some(sums) => *self = sums,
            None => self.unmeasured += 1,
        }
    }

    /// `self` with `length` added to the sums `measure` belongs to.
    fn with(&self, measure: Measure, length: Decimal) -> Option<Self> {
        let mut sums = *self;
        sums.total = self.total.checked_add(length)?;
        // Each sum is at most the total, so the additions below fit.
        let bucket = match measure {
            Measure::Rapid(_) => &mut sums.rapid,
            Measure::Linear(_) => &mut sums.linear,
            Measure::Arc(_) => &mut sums.arc,
            Measure::Unmeasured(_) => return None,
        };
        *bucket = bucket.checked_add(length)?;
        if !matches!(measure, Measure::Rapid(_)) {
            sums.cutting = self.cutting.checked_add(length)?;
        }
        sums.measured += 1;
        Some(sums)
    }

    /// The length of rapid moves.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::path::path_lengths;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\nG3 X0 Y20 R10\nG81 Z-5 R1\n", Dialect::fanuc_mill())?;
    /// let path = path_lengths(&program, 3);
    /// assert_eq!(path.rapid().to_string(), "10.000");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn rapid(&self) -> Decimal {
        self.rapid
    }

    /// The length of linear moves.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::path::path_lengths;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\nG3 X0 Y20 R10\nG81 Z-5 R1\n", Dialect::fanuc_mill())?;
    /// let path = path_lengths(&program, 3);
    /// assert_eq!(path.linear().to_string(), "10.000");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn linear(&self) -> Decimal {
        self.linear
    }

    /// The length of arcs.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::path::path_lengths;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\nG3 X0 Y20 R10\nG81 Z-5 R1\n", Dialect::fanuc_mill())?;
    /// let path = path_lengths(&program, 3);
    /// // A quarter circle of radius 10.
    /// assert_eq!(path.arc().to_string(), "15.708");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn arc(&self) -> Decimal {
        self.arc
    }

    /// The cutting length: linear moves and arcs.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::path::path_lengths;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\nG3 X0 Y20 R10\nG81 Z-5 R1\n", Dialect::fanuc_mill())?;
    /// let path = path_lengths(&program, 3);
    /// assert_eq!(path.cutting().to_string(), "25.708");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn cutting(&self) -> Decimal {
        self.cutting
    }

    /// The length of the whole path.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::path::path_lengths;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\nG3 X0 Y20 R10\nG81 Z-5 R1\n", Dialect::fanuc_mill())?;
    /// let path = path_lengths(&program, 3);
    /// assert_eq!(path.total().to_string(), "35.708");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn total(&self) -> Decimal {
        self.total
    }

    /// The number of motion lines measured.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::path::path_lengths;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\nG3 X0 Y20 R10\nG81 Z-5 R1\n", Dialect::fanuc_mill())?;
    /// let path = path_lengths(&program, 3);
    /// assert_eq!(path.measured(), 3);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn measured(&self) -> usize {
        self.measured
    }

    /// The number of motion lines not measured.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::path::path_lengths;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\nG3 X0 Y20 R10\nG81 Z-5 R1\n", Dialect::fanuc_mill())?;
    /// let path = path_lengths(&program, 3);
    /// // The first move, from an unknown position, and the drilling cycle.
    /// assert_eq!(path.unmeasured(), 2);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn unmeasured(&self) -> usize {
        self.unmeasured
    }
}

/// The path lengths of `program`, each rounded to `digits` decimals (M-4.9).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::path::path_lengths;
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X0 Y0\nG0 X10\nG1 Y10 F200\nG3 X0 Y20 R10\nG81 Z-5 R1\n", Dialect::fanuc_mill())?;
/// let path = path_lengths(&program, 3);
/// assert_eq!(path.total().to_string(), "35.708");
/// assert_eq!(path_lengths(&program, 0).total().to_string(), "36");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[must_use]
pub fn path_lengths(program: &Program, digits: u8) -> PathLengths {
    let mut lengths = PathLengths::new(digits);
    for (_, measure) in segments(program, digits) {
        lengths.add(measure);
    }
    lengths
}

/// The start and end of an axis that moved, or `None` for one that did not.
type Travel = Option<(Decimal, Decimal)>;

/// Measures a rapid, linear or arc move.
fn measure_move(
    motion: Motion,
    line: Line<'_>,
    state: &State,
    dialect: &Dialect,
    digits: u8,
) -> Result<Measure, Reason> {
    let travel = |axis| -> Result<Travel, Reason> {
        if !dialect.is_axis(axis) {
            return Ok(None);
        }
        match (state.start(axis), state.position(axis)) {
            (None, None) => Ok(None),
            (Some(start), Some(end)) => Ok(Some((start, end))),
            _ => Err(Reason::Position),
        }
    };
    let moves = [travel('X')?, travel('Y')?, travel('Z')?];
    let straight = || hypot(moves.iter().flatten().copied(), digits).ok_or(Reason::Range);
    match motion {
        Motion::Rapid => straight().map(Measure::Rapid),
        Motion::Linear => straight().map(Measure::Linear),
        Motion::ArcClockwise => arc(line, state, dialect, true, digits, &moves).map(Measure::Arc),
        Motion::ArcCounterClockwise => {
            arc(line, state, dialect, false, digits, &moves).map(Measure::Arc)
        }
        Motion::Cycle(_) => Err(Reason::Cycle),
    }
}

/// The length of an arc (M-4.4 to M-4.7).
fn arc(
    line: Line<'_>,
    state: &State,
    dialect: &Dialect,
    clockwise: bool,
    digits: u8,
    moves: &[Travel; 3],
) -> Result<Decimal, Reason> {
    let [u, v, normal] = state.plane().axes();
    let known = |position: Option<Decimal>| position.ok_or(Reason::Position);
    let start = (known(state.start(u))?, known(state.start(v))?);
    let end = (known(state.position(u))?, known(state.position(v))?);
    let words = CentreWords::of(line);
    let centre = match words.radius {
        Some(Value::Number(radius)) => {
            centre_from_radius(start, end, radius, clockwise, dialect.arc_tolerance())?
        }
        Some(Value::OutOfRange(_)) => return Err(Reason::Range),
        Some(Value::Expression(_)) | None => {
            centre_from_words((words.of_axis(u), words.of_axis(v)), start, dialect)?
        }
    };
    let squares = sum_of_squares([(centre.0, start.0), (centre.1, start.1)].into_iter())
        .ok_or(Reason::Range)?;
    let radius = squares.root_f64();
    let a0 = libm::atan2(
        difference_f64(start.1, centre.1),
        difference_f64(start.0, centre.0),
    );
    let a1 = libm::atan2(
        difference_f64(end.1, centre.1),
        difference_f64(end.0, centre.0),
    );
    let mut sweep = remainder(if clockwise { a0 - a1 } else { a1 - a0 }, TAU);
    if sweep < 1e-12 {
        sweep = TAU;
    }
    let planar = round_f64(radius * sweep, digits).ok_or(Reason::Range)?;
    let index = [('X', 0), ('Y', 1), ('Z', 2)]
        .into_iter()
        .find_map(|(axis, index)| (axis == normal).then_some(index));
    let along_normal = index.and_then(|index| moves.get(index).copied().flatten());
    match along_normal {
        Some((from, to)) if from != to => {
            hypot([(ZERO, planar), (from, to)].into_iter(), digits).ok_or(Reason::Range)
        }
        _ => Ok(planar),
    }
}

/// The first `R`, `I`, `J` and `K` words of a line, from one pass over it.
#[derive(Default)]
pub(crate) struct CentreWords<'a> {
    pub(crate) radius: Option<Value<'a>>,
    pub(crate) centre: [Option<Value<'a>>; 3],
}

impl<'a> CentreWords<'a> {
    pub(crate) fn of(line: Line<'a>) -> Self {
        let mut words = Self::default();
        let mut tokens = line.tokens();
        while let Some((address, value)) = tokens.next_word_value() {
            let slot = match address {
                'R' => &mut words.radius,
                'I' => &mut words.centre[0],
                'J' => &mut words.centre[1],
                'K' => &mut words.centre[2],
                _ => continue,
            };
            slot.get_or_insert(value);
        }
        words
    }

    /// The centre word of an axis: `I`, `J`, `K` for `X`, `Y`, `Z`.
    pub(crate) fn of_axis(&self, axis: char) -> Option<Value<'a>> {
        let [i, j, k] = self.centre;
        match axis {
            'X' => i,
            'Y' => j,
            _ => k,
        }
    }
}

/// The centre from the plane's centre words (M-4.6).
pub(crate) fn centre_from_words(
    (first, second): (Option<Value<'_>>, Option<Value<'_>>),
    start: (Decimal, Decimal),
    dialect: &Dialect,
) -> Result<(Decimal, Decimal), Reason> {
    if first.is_none() && second.is_none() {
        return Err(Reason::Centre);
    }
    let offset = |word: Option<Value<'_>>| match word {
        None => Ok(ZERO),
        Some(Value::Number(value)) => Ok(value),
        Some(Value::Expression(_)) => Err(Reason::Centre),
        Some(Value::OutOfRange(_)) => Err(Reason::Range),
    };
    let (i, j) = match (offset(first), offset(second)) {
        (Err(Reason::Centre), _) | (_, Err(Reason::Centre)) => return Err(Reason::Centre),
        (i, j) => (i?, j?),
    };
    if dialect.absolute_arc_centres() {
        return Ok((i, j));
    }
    let u = start.0.checked_add(i).ok_or(Reason::Range)?;
    let v = start.1.checked_add(j).ok_or(Reason::Range)?;
    Ok((u, v))
}

/// The centre from `R`, in nctab's floating-point steps (M-4.5).
#[allow(
    clippy::manual_midpoint,
    reason = "the reference's operations, in its order"
)]
fn centre_from_radius(
    start: (Decimal, Decimal),
    end: (Decimal, Decimal),
    radius: Decimal,
    clockwise: bool,
    tolerance: Decimal,
) -> Result<(Decimal, Decimal), Reason> {
    if !radius_reaches(start, end, radius, tolerance) {
        return Err(Reason::Centre);
    }
    let (su, sv) = (start.0.to_f64(), start.1.to_f64());
    let (eu, ev) = (end.0.to_f64(), end.1.to_f64());
    let (mu, mv) = ((su + eu) / 2.0, (sv + ev) / 2.0);
    let (du, dv) = (eu - su, ev - sv);
    let chord2 = du * du + dv * dv;
    let r = radius.to_f64().abs();
    let h2 = r * r - chord2 / 4.0;
    let h = h2.max(0.0).sqrt();
    let chord = chord2.sqrt();
    let (nu, nv) = (-dv / chord, du / chord);
    let mut sign = if clockwise { -1.0 } else { 1.0 };
    if radius.mantissa() < 0 {
        sign = -sign;
    }
    let (cu, cv) = (mu + sign * h * nu, mv + sign * h * nv);
    let centre = (round_f64(cu, 4), round_f64(cv, 4));
    match centre {
        (Some(u), Some(v)) => Ok((u, v)),
        _ => Err(Reason::Range),
    }
}

/// Whether M-4.5 finds a centre for `radius` in its steps 3 and 4: the chord is
/// not 0, and the radius reaches half of it within the reference's `1e-9` of
/// `h²` or, compared exactly, within `tolerance` (N-5.1 step 6).
#[allow(
    clippy::float_cmp,
    reason = "an exact zero chord, as the reference tests it"
)]
pub(crate) fn radius_reaches(
    start: (Decimal, Decimal),
    end: (Decimal, Decimal),
    radius: Decimal,
    tolerance: Decimal,
) -> bool {
    let (du, dv) = (
        end.0.to_f64() - start.0.to_f64(),
        end.1.to_f64() - start.1.to_f64(),
    );
    let chord2 = du * du + dv * dv;
    if chord2 == 0.0 {
        return false;
    }
    let r = radius.to_f64().abs();
    let h2 = r * r - chord2 / 4.0;
    h2 >= -1e-9 || within_tolerance(start, end, radius, tolerance)
}

/// Whether a tolerance above 0 lets the chord from `start` to `end` be at most
/// `2(|radius| + tolerance)`, compared exactly (M-4.5, M-1.5).
fn within_tolerance(
    start: (Decimal, Decimal),
    end: (Decimal, Decimal),
    radius: Decimal,
    tolerance: Decimal,
) -> bool {
    if tolerance.mantissa() <= 0 {
        return false;
    }
    // A decimal's mantissa is at most 18 digits, so its negation fits.
    let magnitude = Decimal::from_valid_parts(radius.mantissa().abs(), radius.scale());
    let Some(bound) = magnitude
        .checked_add(tolerance)
        .and_then(|half| half.checked_add(half))
    else {
        return false;
    };
    let chord = sum_of_squares([(start.0, end.0), (start.1, end.1)].into_iter());
    let limit = sum_of_squares([(ZERO, bound)].into_iter());
    match (chord, limit) {
        (Some(chord), Some(limit)) => chord.at_most(&limit),
        _ => false,
    }
}

/// How much the radii of an arc about `centre` differ at `start` and at `end`
/// (N-5.1 step 8): `None` when by at most `tolerance`, compared exactly;
/// otherwise the exact difference rounded to 4 decimals, ties to even, in
/// units of 10^−4. `None` too if a value does not fit, which the range of a
/// decimal rules out.
#[cfg(feature = "lint")]
pub(crate) fn radius_mismatch(
    start: (Decimal, Decimal),
    end: (Decimal, Decimal),
    centre: (Decimal, Decimal),
    tolerance: Decimal,
) -> Option<u128> {
    // Radii that differ by clearly less than the tolerance in floating point
    // differ by less exactly: the error of each radius is far below the
    // margin, which grows with the size of the coordinates.
    let values = [start.0, start.1, end.0, end.1, centre.0, centre.1].map(Decimal::to_f64);
    let [sx, sy, ex, ey, cx, cy] = values;
    let size = values
        .iter()
        .fold(1.0_f64, |size, value| size.max(value.abs()));
    let radius = |x: f64, y: f64| libm::sqrt((x - cx) * (x - cx) + (y - cy) * (y - cy));
    let difference = (radius(sx, sy) - radius(ex, ey)).abs();
    if difference + 1e-12 * size < tolerance.to_f64() {
        return None;
    }
    exact_radius_mismatch(start, end, centre, tolerance)
}

/// [`radius_mismatch`] without its floating-point shortcut.
#[cfg(feature = "lint")]
fn exact_radius_mismatch(
    start: (Decimal, Decimal),
    end: (Decimal, Decimal),
    centre: (Decimal, Decimal),
    tolerance: Decimal,
) -> Option<u128> {
    let r0 = sum_of_squares([(centre.0, start.0), (centre.1, start.1)].into_iter())?;
    let r1 = sum_of_squares([(centre.0, end.0), (centre.1, end.1)].into_iter())?;
    let difference = RootDifference::new(&r0, &r1)?;
    let mantissa = u128::try_from(tolerance.mantissa()).ok()?;
    match difference.compare(mantissa, tolerance.scale())? {
        core::cmp::Ordering::Greater => difference.rounded(),
        _ => None,
    }
}

/// `|√x − √y|` for two sums of squares at one scale: `√(sum) × 10^(−scale)`
/// each, the larger first.
#[cfg(feature = "lint")]
struct RootDifference {
    x: Big,
    y: Big,
    scale: u8,
}

#[cfg(feature = "lint")]
impl RootDifference {
    fn new(a: &Squares, b: &Squares) -> Option<Self> {
        let scale = a.scale.max(b.scale);
        let at = |squares: &Squares| {
            Big::from_wide(squares.sum).scaled(2 * u32::from(scale - squares.scale))
        };
        let (a, b) = (at(a)?, at(b)?);
        let (x, y) = if a >= b { (a, b) } else { (b, a) };
        Some(Self { x, y, scale })
    }

    /// How `|√x − √y|` compares with `threshold × 10^(−scale)`, exactly.
    ///
    /// With all three brought to one scale, √x − √y − t has the sign of
    /// x − (√y + t)² = L − 2t√y, where L = x − y − t²: negative when L < 0,
    /// otherwise the sign of L² − 4t²y.
    fn compare(&self, threshold: u128, scale: u8) -> Option<core::cmp::Ordering> {
        self.compare_small(threshold, scale)
            .or_else(|| self.compare_big(threshold, scale))
    }

    /// [`compare`](Self::compare) in 768 bits.
    fn compare_big(&self, threshold: u128, scale: u8) -> Option<core::cmp::Ordering> {
        let common = self.scale.max(scale);
        let x = self.x.scaled(2 * u32::from(common - self.scale))?;
        let y = self.y.scaled(2 * u32::from(common - self.scale))?;
        let t = Big::from_u128(threshold).scaled(u32::from(common - scale))?;
        let t2 = t.mul(t)?;
        let Some(l) = x.sub(y.add(t2)?) else {
            return Some(core::cmp::Ordering::Less);
        };
        Some(l.mul(l)?.cmp(&t2.mul(y)?.multiplied(4)?))
    }

    /// [`compare`](Self::compare) in 128 bits, for the values of most
    /// programs; `None` when a step does not fit, and the caller goes on in
    /// 768.
    fn compare_small(&self, threshold: u128, scale: u8) -> Option<core::cmp::Ordering> {
        let common = self.scale.max(scale);
        let factor = 10_u128.checked_pow(2 * u32::from(common - self.scale))?;
        let x = self.x.to_u128()?.checked_mul(factor)?;
        let y = self.y.to_u128()?.checked_mul(factor)?;
        let t = threshold.checked_mul(10_u128.checked_pow(u32::from(common - scale))?)?;
        let t2 = t.checked_mul(t)?;
        let Some(l) = x.checked_sub(y.checked_add(t2)?) else {
            return Some(core::cmp::Ordering::Less);
        };
        let right = t2.checked_mul(y)?.checked_mul(4)?;
        Some(l.checked_mul(l)?.cmp(&right))
    }

    /// The difference rounded to 4 decimals, ties to even, in units of
    /// 10^−4: the `k` with `(k − ½) < d·10^4 ≤ (k + ½)`, found from an
    /// estimate and exact comparisons with the boundaries `(10k + 5)·10^−5`.
    fn rounded(&self) -> Option<u128> {
        // Whether the difference is at most k + ½ units, and equal to it.
        let at_most = |k: u128| -> Option<core::cmp::Ordering> {
            self.compare(k.checked_mul(10)?.checked_add(5)?, 5)
        };
        let below = |k: u128| at_most(k).map(|order| order != core::cmp::Ordering::Greater);
        let estimate = self.estimate();
        let margin = estimate / 1_000_000_000 + 2;
        let mut low = estimate.saturating_sub(margin);
        let mut high = estimate.saturating_add(margin);
        while !below(high)? {
            high = high.checked_mul(2)?.checked_add(1)?;
        }
        while low > 0 && below(low - 1)? {
            low /= 2;
        }
        // The smallest k in [low, high] with d ≤ k + ½.
        while low < high {
            let middle = low + (high - low) / 2;
            if below(middle)? {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        if low % 2 == 1 && at_most(low)? == core::cmp::Ordering::Equal {
            low += 1;
        }
        Some(low)
    }

    /// `d·10^4` from `f64`s, as (x − y) / (√x + √y): close to it, if not
    /// exact, and 0 when it is not finite.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "an estimate, saturated, that the exact comparisons correct"
    )]
    fn estimate(&self) -> u128 {
        let difference = self.x.sub(self.y).map_or(0.0, Big::to_f64);
        let sum = libm::sqrt(self.x.to_f64()) + libm::sqrt(self.y.to_f64());
        let units = difference / sum * libm::pow(10.0, 4.0 - f64::from(self.scale));
        if units.is_finite() && units > 0.0 {
            units as u128
        } else {
            0
        }
    }
}

/// `x mod y` for `y > 0`, in `[0, y)`, as Python's `%` on floats.
#[allow(
    clippy::float_cmp,
    reason = "an exact zero remainder, as the reference tests it"
)]
fn remainder(x: f64, y: f64) -> f64 {
    let rem = x % y;
    if rem == 0.0 {
        0.0
    } else if rem < 0.0 {
        rem + y
    } else {
        rem
    }
}

/// `√(Σ (b − a)²)` over `pairs`, exact, rounded to `digits` decimals, ties
/// away from zero; `None` if it does not fit a decimal.
fn hypot(pairs: impl Iterator<Item = (Decimal, Decimal)> + Clone, digits: u8) -> Option<Decimal> {
    let squares = sum_of_squares(pairs)?;
    // ⌊√N⌋ with N = S · 10^(2(digits + 1) − 2·scale) is the length with one
    // more decimal, truncated; ⌊√⌊x⌋⌋ = ⌊√x⌋, so flooring N loses nothing.
    let shift = 2 * (i32::from(digits) + 1) - 2 * i32::from(squares.scale);
    let n = match squares.sum.to_u128() {
        // Most sums fit 128 bits; then so must N, or the length does not fit.
        Some(sum) if shift >= 0 => sum.checked_mul(10_u128.checked_pow(shift.unsigned_abs())?)?,
        Some(sum) => sum / 10_u128.checked_pow(shift.unsigned_abs())?,
        None => squares.sum.shifted(shift)?.to_u128()?,
    };
    let rounded = (n.isqrt() + 5) / 10;
    Decimal::new(i64::try_from(rounded).ok()?, digits)
}

/// A sum of squares: `sum × 10^(−2·scale)`.
struct Squares {
    sum: Wide,
    scale: u8,
}

/// `Σ (b − a)²` over `pairs`, exact.
fn sum_of_squares(pairs: impl Iterator<Item = (Decimal, Decimal)> + Clone) -> Option<Squares> {
    let scale = pairs
        .clone()
        .map(|(a, b)| a.scale().max(b.scale()))
        .max()
        .unwrap_or(0);
    let mut sum = Wide::ZERO;
    let mut small = Some(0_u128);
    for (a, b) in pairs {
        // Each value is below 10^18 at a scale of at most 18: the difference is
        // below 2 × 10^36 < 2^121, and three squares stay below 2^244.
        let difference = widen(b, scale) - widen(a, scale);
        let magnitude = difference.unsigned_abs();
        // While the sum fits 128 bits it is kept there, which is faster.
        if let Some(total) = small {
            let next = magnitude
                .checked_mul(magnitude)
                .and_then(|square| total.checked_add(square));
            if next.is_some() {
                small = next;
                continue;
            }
            sum = Wide::from_u128(total);
            small = None;
        }
        sum = sum.add(Wide::product(magnitude, magnitude))?;
    }
    if let Some(total) = small {
        sum = Wide::from_u128(total);
    }
    Some(Squares { sum, scale })
}

/// The mantissa of `value` at `scale`, at least its own.
fn widen(value: Decimal, scale: u8) -> i128 {
    let factor = 10_i128.pow(u32::from(scale.saturating_sub(value.scale())));
    i128::from(value.mantissa()) * factor
}

/// The nearest `f64` to `b − a`, from the exact difference.
fn difference_f64(b: Decimal, a: Decimal) -> f64 {
    let scale = a.scale().max(b.scale());
    let difference = widen(b, scale) - widen(a, scale);
    parse_f64(difference < 0, difference.unsigned_abs(), -i32::from(scale))
}

impl Squares {
    /// Whether `self ≤ other`, exactly.
    fn at_most(&self, other: &Self) -> bool {
        let scale = self.scale.max(other.scale);
        let at = |squares: &Self| squares.sum.shifted(2 * i32::from(scale - squares.scale));
        match (at(self), at(other)) {
            (Some(a), Some(b)) => a.0.iter().rev().le(b.0.iter().rev()),
            // Past 256 bits: that side is the larger.
            (None, _) => false,
            (Some(_), None) => true,
        }
    }

    /// `√(sum) × 10^(−scale)` as an `f64`, from at least 28 significant digits
    /// of the root (M-4.7).
    fn root_f64(&self) -> f64 {
        const LOW: u128 = 10_u128.pow(36);
        const HIGH: u128 = 10_u128.pow(38);
        // The root is √n × 10^exponent; bring n into [10^36, 10^38) so that its
        // root has 18 or 19 digits.
        let mut n = self.sum;
        let mut exponent = -i32::from(self.scale);
        let mut value = loop {
            match n.to_u128() {
                Some(value) if value < HIGH => break value,
                _ => {
                    n = n.divided(100);
                    exponent += 1;
                }
            }
        };
        if value == 0 {
            return 0.0;
        }
        while value < LOW {
            value *= 100;
            exponent -= 1;
        }
        // √n = q + r / (q + √n), and q + √n lies in [2q, 2q + 1): ten more digits
        // from r / (2q + 1), truncated.
        let q = value.isqrt();
        let r = value - q * q;
        let fraction = r * 10_u128.pow(10) / (2 * q + 1);
        let (Ok(q), Ok(fraction)) = (u64::try_from(q), u64::try_from(fraction)) else {
            return f64::NAN;
        };
        parse_root(q, fraction, exponent - 10)
    }
}

/// The `f64` nearest to `(whole × 10^10 + fraction) × 10^exponent`, for
/// `fraction` below 10^10: the digits are written by hand, which is several
/// times faster than formatting a `u128`.
fn parse_root(whole: u64, fraction: u64, exponent: i32) -> f64 {
    /// Fills `out` with the low digits of `n`, zero-padded.
    fn put(out: &mut [u8], mut n: u64) {
        for byte in out.iter_mut().rev() {
            *byte = b'0' + u8::try_from(n % 10).unwrap_or(0);
            n /= 10;
        }
    }
    let width = |n: u64| n.checked_ilog10().map_or(1, |d| d as usize + 1);
    let power = u64::from(exponent.unsigned_abs());
    let (whole_width, power_width) = (width(whole), width(power));
    let mut buffer = [0_u8; 48];
    let written = (|| {
        let (whole_part, rest) = buffer.split_at_mut_checked(whole_width)?;
        put(whole_part, whole);
        let (fraction_part, rest) = rest.split_at_mut_checked(10)?;
        put(fraction_part, fraction);
        let (marks, rest) = rest.split_at_mut_checked(2)?;
        marks.copy_from_slice(if exponent < 0 { b"e-" } else { b"e+" });
        put(rest.get_mut(..power_width)?, power);
        Some(())
    })();
    if written.is_none() {
        return f64::NAN;
    }
    let length = whole_width + 12 + power_width;
    buffer
        .get(..length)
        .and_then(|text| core::str::from_utf8(text).ok())
        .and_then(|text| text.parse().ok())
        .unwrap_or(f64::NAN)
}

/// The `f64` nearest to `±mantissa × 10^exponent`, correctly rounded.
fn parse_f64(negative: bool, mantissa: u128, exponent: i32) -> f64 {
    use core::fmt::Write;

    if let Some(value) = exact_f64(negative, mantissa, exponent) {
        return value;
    }
    let mut text = StackText::<64>::new();
    let sign = if negative { "-" } else { "" };
    let written = write!(text, "{sign}{mantissa}e{exponent}");
    written
        .ok()
        .and_then(|()| text.as_str()?.parse().ok())
        .unwrap_or(f64::NAN)
}

/// `x` rounded to `digits` decimals from its shortest decimal form, ties away
/// from zero; `None` if it is not finite or does not fit a decimal.
fn round_f64(x: f64, digits: u8) -> Option<Decimal> {
    if !x.is_finite() {
        return None;
    }
    let Some(magnitude) = round_binary(x, digits) else {
        return round_shortest(x, digits);
    };
    let magnitude = i64::try_from(magnitude).ok()?;
    Decimal::new(if x < 0.0 { -magnitude } else { magnitude }, digits)
}

/// The magnitude of [`round_f64`] times 10^digits, from the exact binary value
/// of `x`. It is the same when no rounding boundary lies within half an ulp of
/// `x`: every decimal that reads back as `x`, the shortest included, is then on
/// the same side of every boundary. `None` when that is not certain, and for
/// zero, subnormal and large values: the caller then goes through the digits.
fn round_binary(x: f64, digits: u8) -> Option<u128> {
    const FRACTION_BITS: u32 = 52;
    let bits = x.to_bits();
    let biased = i32::try_from((bits >> FRACTION_BITS) & 0x7ff).ok()?;
    if biased == 0 {
        return None;
    }
    // |x| = m × 2^−shift, with 2^52 ≤ m < 2^53, so an ulp of x is 2^−shift.
    let m = (bits & ((1 << FRACTION_BITS) - 1)) | (1 << FRACTION_BITS);
    let shift = 1075 - biased;
    if !(1..=127).contains(&shift) {
        return None;
    }
    let shift = shift.unsigned_abs();
    // |x| × 10^digits = scaled / 2^shift; below 2^53 × 10^18 < 2^113.
    let scaled = u128::from(m) * 10_u128.pow(u32::from(digits));
    let k = (scaled + (1 << (shift - 1))) >> shift;
    // In units of 2^−(shift+1): x is 2·scaled, the boundaries around k are
    // (2k ∓ 1)·2^shift, and half an ulp of x, times 10^digits, is 10^digits.
    let twice = scaled << 1;
    let lower = (2 * k).checked_sub(1).map_or(0, |b| b << shift);
    let upper = (2 * k + 1).checked_shl(shift)?;
    let tolerance = 10_u128.pow(u32::from(digits));
    if twice.saturating_sub(lower) <= tolerance || upper.saturating_sub(twice) <= tolerance {
        return None;
    }
    Some(k)
}

/// [`round_f64`] through the shortest decimal digits of `x`.
fn round_shortest(x: f64, digits: u8) -> Option<Decimal> {
    use core::fmt::Write;

    // `{:e}` writes the shortest digits that read back as `x`: `-1.2345e-7`.
    let mut text = StackText::<32>::new();
    write!(text, "{x:e}").ok()?;
    let text = text.as_str()?;
    let (negative, text) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    let (digits_text, exponent) = text.split_once('e')?;
    let exponent: i32 = exponent.parse().ok()?;
    let mut mantissa: u128 = 0;
    let mut count: i32 = 0;
    for byte in digits_text.bytes().filter(u8::is_ascii_digit) {
        mantissa = mantissa * 10 + u128::from(byte - b'0');
        count += 1;
    }
    // x = mantissa × 10^(exponent − count + 1); scaled by 10^digits.
    let power = exponent - count + 1 + i32::from(digits);
    let scaled = if power >= 0 {
        mantissa.checked_mul(10_u128.checked_pow(power.unsigned_abs())?)?
    } else if power < -38 {
        0
    } else {
        let unit = 10_u128.pow(power.unsigned_abs());
        mantissa / unit + u128::from(mantissa % unit >= unit - unit / 2)
    };
    let scaled = i64::try_from(scaled).ok()?;
    Decimal::new(if negative { -scaled } else { scaled }, digits)
}

/// An unsigned 256-bit integer, for exact sums of squares: four 64-bit limbs,
/// least significant first.
#[derive(Clone, Copy)]
struct Wide([u64; 4]);

/// The low 64 bits.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the truncation is the point"
)]
const fn low(value: u128) -> u64 {
    value as u64
}

impl Wide {
    const ZERO: Self = Self([0; 4]);

    /// `value`.
    const fn from_u128(value: u128) -> Self {
        Self([low(value), low(value >> 64), 0, 0])
    }

    /// `a × b`.
    fn product(a: u128, b: u128) -> Self {
        let (a0, a1) = (u128::from(low(a)), a >> 64);
        let (b0, b1) = (u128::from(low(b)), b >> 64);
        let p00 = a0 * b0;
        let p01 = a0 * b1;
        let p10 = a1 * b0;
        let p11 = a1 * b1;
        let middle = (p00 >> 64) + u128::from(low(p01)) + u128::from(low(p10));
        let high = (middle >> 64) + (p01 >> 64) + (p10 >> 64) + u128::from(low(p11));
        let top = (high >> 64) + (p11 >> 64);
        Self([low(p00), low(middle), low(high), low(top)])
    }

    /// `self + other`, or `None` past 256 bits.
    fn add(self, other: Self) -> Option<Self> {
        let mut out = [0; 4];
        let mut carry = 0_u128;
        for (limb, (a, b)) in out.iter_mut().zip(self.0.into_iter().zip(other.0)) {
            let sum = u128::from(a) + u128::from(b) + carry;
            *limb = low(sum);
            carry = sum >> 64;
        }
        (carry == 0).then_some(Self(out))
    }

    /// `self × factor`, or `None` past 256 bits.
    fn multiplied(self, factor: u64) -> Option<Self> {
        let mut out = [0; 4];
        let mut carry = 0_u128;
        for (limb, a) in out.iter_mut().zip(self.0) {
            let product = u128::from(a) * u128::from(factor) + carry;
            *limb = low(product);
            carry = product >> 64;
        }
        (carry == 0).then_some(Self(out))
    }

    /// `⌊self / divisor⌋`, for a divisor above 0.
    fn divided(self, divisor: u64) -> Self {
        let divisor = u128::from(divisor.max(1));
        let mut out = [0; 4];
        let mut rest = 0_u128;
        for (limb, a) in out.iter_mut().zip(self.0).rev() {
            let current = (rest << 64) | u128::from(a);
            *limb = low(current / divisor);
            rest = current % divisor;
        }
        Self(out)
    }

    /// `⌊self × 10^shift⌋`, or `None` past 256 bits.
    fn shifted(self, shift: i32) -> Option<Self> {
        const STEP: u32 = 19;
        let mut value = self;
        let mut left = shift.unsigned_abs();
        while left > 0 {
            let factor = 10_u64.pow(left.min(STEP));
            value = if shift > 0 {
                value.multiplied(factor)?
            } else {
                value.divided(factor)
            };
            left = left.saturating_sub(STEP);
        }
        Some(value)
    }

    /// The value, if it fits 128 bits.
    fn to_u128(self) -> Option<u128> {
        let [a, b, c, d] = self.0;
        (c == 0 && d == 0).then_some(u128::from(a) | (u128::from(b) << 64))
    }
}

/// The limbs of a [`Big`].
#[cfg(feature = "lint")]
const BIG_LIMBS: usize = 12;

/// An unsigned 768-bit integer, for exact comparisons of differences of roots
/// (N-5.1 step 8): twelve 64-bit limbs, least significant first. A sum of two
/// squares is below 2^244 (see [`sum_of_squares`]), below 2^364 once brought
/// to a scale of 18 more, and the products of two such sums stay below 2^730.
#[cfg(feature = "lint")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Big([u64; BIG_LIMBS]);

#[cfg(feature = "lint")]
impl Big {
    fn from_wide(value: Wide) -> Self {
        let mut out = [0; BIG_LIMBS];
        for (limb, part) in out.iter_mut().zip(value.0) {
            *limb = part;
        }
        Self(out)
    }

    fn from_u128(value: u128) -> Self {
        Self::from_wide(Wide::from_u128(value))
    }

    /// The value, if it fits 128 bits.
    fn to_u128(self) -> Option<u128> {
        match self.0 {
            [a, b, rest @ ..] if rest.iter().all(|&limb| limb == 0) => {
                Some(u128::from(a) | (u128::from(b) << 64))
            }
            _ => None,
        }
    }

    /// `self + other`, or `None` past 768 bits.
    fn add(self, other: Self) -> Option<Self> {
        let mut out = [0; BIG_LIMBS];
        let mut carry = 0_u128;
        for (limb, (a, b)) in out.iter_mut().zip(self.0.into_iter().zip(other.0)) {
            let sum = u128::from(a) + u128::from(b) + carry;
            *limb = low(sum);
            carry = sum >> 64;
        }
        (carry == 0).then_some(Self(out))
    }

    /// `self − other`, or `None` below 0.
    fn sub(self, other: Self) -> Option<Self> {
        let mut out = [0; BIG_LIMBS];
        let mut borrow = false;
        for (limb, (a, b)) in out.iter_mut().zip(self.0.into_iter().zip(other.0)) {
            let (difference, first) = a.overflowing_sub(b);
            let (difference, second) = difference.overflowing_sub(u64::from(borrow));
            *limb = difference;
            borrow = first || second;
        }
        (!borrow).then_some(Self(out))
    }

    /// `self × factor`, or `None` past 768 bits.
    fn multiplied(self, factor: u64) -> Option<Self> {
        let mut out = [0; BIG_LIMBS];
        let mut carry = 0_u128;
        for (limb, a) in out.iter_mut().zip(self.0) {
            let product = u128::from(a) * u128::from(factor) + carry;
            *limb = low(product);
            carry = product >> 64;
        }
        (carry == 0).then_some(Self(out))
    }

    /// `self × other`, or `None` past 768 bits.
    fn mul(self, other: Self) -> Option<Self> {
        let mut out = [0; BIG_LIMBS];
        for (i, a) in self.0.into_iter().enumerate() {
            if a == 0 {
                continue;
            }
            let mut carry = 0_u128;
            for (j, b) in other.0.into_iter().enumerate() {
                let Some(limb) = out.get_mut(i + j) else {
                    if b != 0 || carry != 0 {
                        return None;
                    }
                    continue;
                };
                // At most (2^64 − 1)² + 2(2^64 − 1) = 2^128 − 1.
                let sum = u128::from(a) * u128::from(b) + u128::from(*limb) + carry;
                *limb = low(sum);
                carry = sum >> 64;
            }
            if carry != 0 {
                return None;
            }
        }
        Some(Self(out))
    }

    /// `self × 10^power`, or `None` past 768 bits.
    fn scaled(self, power: u32) -> Option<Self> {
        const STEP: u32 = 19;
        let mut value = self;
        let mut left = power;
        while left > 0 {
            value = value.multiplied(10_u64.pow(left.min(STEP)))?;
            left = left.saturating_sub(STEP);
        }
        Some(value)
    }

    /// The nearest `f64`, or close to it.
    #[allow(
        clippy::cast_precision_loss,
        reason = "an estimate, that exact comparisons correct"
    )]
    fn to_f64(self) -> f64 {
        const LIMB: f64 = 18_446_744_073_709_551_616.0;
        self.0
            .iter()
            .rev()
            .fold(0.0, |value, &limb| value.mul_add(LIMB, limb as f64))
    }
}

#[cfg(feature = "lint")]
impl Ord for Big {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.0.iter().rev().cmp(other.0.iter().rev())
    }
}

#[cfg(feature = "lint")]
impl PartialOrd for Big {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::{Decimal, Wide, round_binary, round_f64, round_shortest, sum_of_squares};
    use proptest::prelude::*;

    /// The binary path, when it answers, rounds as the shortest digits do.
    fn agrees(x: f64, digits: u8) -> Result<(), TestCaseError> {
        if let Some(magnitude) = round_binary(x, digits) {
            let expected = round_shortest(x.abs(), digits).map(|d| d.mantissa().unsigned_abs());
            prop_assert_eq!(
                Some(magnitude),
                expected.map(u128::from),
                "{} to {}",
                x,
                digits
            );
        }
        Ok(())
    }

    #[test]
    fn ties_and_near_ties() {
        for (x, digits, expected) in [
            (0.0005, 3, "0.001"),
            (2.5, 0, "3"),
            (-2.5, 0, "-3"),
            (1.0005, 3, "1.001"),
            (0.1 + 0.2, 1, "0.3"),
            (15.707_963_267_948_966, 3, "15.708"),
            (1e-300, 3, "0.000"),
            (0.0, 2, "0.00"),
            (-0.0, 2, "0.00"),
        ] {
            let rounded = round_f64(x, digits).map(|d| d.to_string());
            assert_eq!(rounded.as_deref(), Some(expected), "{x} to {digits}");
        }
        assert_eq!(round_f64(1e300, 3), None);
        assert_eq!(round_f64(f64::NAN, 3), None);
    }

    #[test]
    fn wide_arithmetic() {
        let ten = |n: u32| 10_u128.pow(n);
        let square = Wide::product(ten(20), ten(20));
        assert_eq!(square.to_u128(), None, "10^40 needs more than 128 bits");
        assert_eq!(square.shifted(-2).and_then(Wide::to_u128), Some(ten(38)));
        assert_eq!(square.shifted(-21).and_then(Wide::to_u128), Some(ten(19)));
        let odd = Wide::product(ten(20) + 7, ten(20) + 7);
        // (10^20 + 7)² = 10^40 + 14·10^20 + 49.
        assert_eq!(
            odd.shifted(-3).and_then(Wide::to_u128),
            Some(ten(37) + 14 * ten(17))
        );
        assert_eq!(odd.shifted(-41).and_then(Wide::to_u128), Some(0));
        assert_eq!(Wide::product(3, 7).to_u128(), Some(21));
        let max = u128::MAX >> 7;
        let square = Wide::product(max, max);
        assert!(square.add(square).is_some());
        // (2^128 − 1)² + 2·(2^128 − 1) = 2^256 − 1 fits; one more does not.
        let top = Wide::product(u128::MAX, u128::MAX);
        assert!(top.add(Wide::product(u128::MAX, 2)).is_some());
        assert!(top.add(Wide::product(u128::MAX, 3)).is_none());
    }

    #[test]
    fn squares_compare_exactly_across_scales() {
        let d = |text: &str| text.parse::<Decimal>().unwrap();
        let squares = |a: &str, b: &str| sum_of_squares([(d(a), d(b))].into_iter()).unwrap();
        // Sums at scales 3, 7, 0, 17 and 18 are aligned before they are compared.
        assert!(squares("0", "7.004").at_most(&squares("0", "7.004")));
        assert!(squares("0", "7.004").at_most(&squares("0", "7.0040001")));
        assert!(!squares("0", "7.0040001").at_most(&squares("0", "7.004")));
        assert!(squares("0", "7").at_most(&squares("0", "7.00000000000000001")));
        assert!(!squares("0", "7.00000000000000001").at_most(&squares("0", "7")));
        // The largest square at scale 0 against the smallest at scale 18.
        let huge = squares("-999999999999999999", "999999999999999999");
        assert!(!huge.at_most(&squares("0", "0.000000000000000001")));
        assert!(squares("0", "0.000000000000000001").at_most(&huge));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(20_000))]

        #[test]
        fn binary_rounding_agrees_with_the_digits(
            mantissa in 1_u64..(1 << 53),
            exponent in -80_i32..20,
            digits in 0_u8..=12,
        ) {
            #[allow(clippy::cast_precision_loss)]
            let x = mantissa as f64 * 2_f64.powi(exponent);
            agrees(x, digits)?;
            agrees(-x, digits)?;
        }

        #[test]
        fn decimal_ties_agree_with_the_digits(whole in 0_u32..100_000, digits in 0_u8..=6) {
            // k + 0.5 at `digits` decimals, and its neighbours.
            let text = format!("{whole}5e-{}", u32::from(digits) + 1);
            let x: f64 = text.parse().unwrap();
            for y in [x, f64::from_bits(x.to_bits() + 1), f64::from_bits(x.to_bits() - 1)] {
                agrees(y, digits)?;
            }
        }
    }
}

#[cfg(test)]
#[cfg(feature = "lint")]
mod exact_tests {
    use super::{
        Big, Decimal, RootDifference, exact_radius_mismatch, radius_mismatch, sum_of_squares,
    };
    use core::cmp::Ordering;
    use proptest::prelude::*;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    /// `|√a − √b|` for the squares of `a` and `b` from 0.
    fn roots(a: &str, b: &str) -> RootDifference {
        let square = |x: &str| sum_of_squares([(d("0"), d(x))].into_iter()).unwrap();
        // √(a²) = |a|: a stand-in for any sum of squares.
        RootDifference::new(&square(a), &square(b)).unwrap()
    }

    #[test]
    fn big_arithmetic() {
        let two64 = Big::from_u128(1 << 64);
        let mut top = Big::from_u128(1);
        for _ in 0..11 {
            top = top.mul(two64).unwrap();
        }
        // 2^704 × 2^64 is past 768 bits; 2^704 × (2^64 − 1) is not.
        assert!(top.mul(two64).is_none());
        assert!(top.multiplied(u64::MAX).is_some());
        let max = top
            .multiplied(u64::MAX)
            .unwrap()
            .add(top.sub(Big::from_u128(1)).unwrap());
        assert!(max.and_then(|max| max.add(Big::from_u128(1))).is_none());
        assert!(Big::from_u128(3).sub(Big::from_u128(4)).is_none());
        assert_eq!(
            Big::from_u128(3).sub(Big::from_u128(3)),
            Some(Big::from_u128(0))
        );
        assert!(Big::from_u128(u128::MAX).scaled(38).is_some());
        assert!(top < top.add(Big::from_u128(1)).unwrap());
        assert!(Big::from_u128(10).scaled(229).is_some());
        assert!(Big::from_u128(10).scaled(231).is_none());
    }

    #[test]
    fn root_differences_compare_exactly() {
        // 3 − 2 = 1 exactly, at scales 0 and 18.
        assert_eq!(roots("3", "2").compare(1, 0), Some(Ordering::Equal));
        assert_eq!(
            roots("3", "2").compare(1_000_000_000_000_000_000, 18),
            Some(Ordering::Equal)
        );
        assert_eq!(roots("2", "3").compare(999, 3), Some(Ordering::Greater));
        assert_eq!(roots("2", "3").compare(1001, 3), Some(Ordering::Less));
        // 0.000000000000000001 apart at a scale of 18.
        let tiny = roots("0.100000000000000001", "0.1");
        assert_eq!(tiny.compare(1, 18), Some(Ordering::Equal));
        assert_eq!(tiny.compare(0, 0), Some(Ordering::Greater));
        assert_eq!(roots("5", "5").compare(0, 0), Some(Ordering::Equal));
    }

    #[test]
    fn irrational_radii() {
        let p = |x: &str, y: &str| (d(x), d(y));
        // √2 − 1 = 0.41421356237…
        let mismatch =
            |tolerance| radius_mismatch(p("1", "1"), p("1", "0"), p("0", "0"), d(tolerance));
        assert_eq!(mismatch("0.41421356"), Some(4142));
        assert_eq!(mismatch("0.41421357"), None);
        // √(2·10^24) − 10^12 = 414213562373.0950488…
        let far = radius_mismatch(
            p("1000000000000", "1000000000000"),
            p("1000000000000", "0"),
            p("0", "0"),
            d("0.001"),
        );
        assert_eq!(far, Some(4_142_135_623_730_950));
        // The largest radii: (10^18 − 1)√2 − (10^18 − 1).
        let huge = radius_mismatch(
            p("999999999999999999", "999999999999999999"),
            p("999999999999999999", "0"),
            p("0", "0"),
            d("0"),
        );
        assert_eq!(huge, Some(4_142_135_623_730_950_483_875));
    }

    /// `|√x − √y| × 10^4` for small integer squares at scale `s`, from integer
    /// roots with 6 more digits: `None` within 10^−5 of a rounding boundary.
    fn reference(x: u128, y: u128, s: u32) -> Option<u128> {
        let shift = 10_u128.pow(2 * (10 - s));
        let (rx, ry) = ((x * shift).isqrt(), (y * shift).isqrt());
        let difference = rx.abs_diff(ry);
        let (units, rest) = (difference / 1_000_000, difference % 1_000_000);
        if rest.abs_diff(500_000) <= 10 {
            return None;
        }
        Some(units + u128::from(rest > 500_000))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(20_000))]

        #[test]
        fn both_widths_compare_alike(
            a in 0_i64..1_000_000_000,
            b in 0_i64..1_000_000_000,
            scale in 0_u8..=9,
            threshold in 0_u128..1_000_000_000,
            threshold_scale in 0_u8..=12,
        ) {
            let at = |m: i64| Decimal::new(m, scale).unwrap();
            let zero = Decimal::new(0, 0).unwrap();
            let square = |m: i64| sum_of_squares([(zero, at(m))].into_iter()).unwrap();
            let roots = RootDifference::new(&square(a), &square(b)).unwrap();
            if let Some(small) = roots.compare_small(threshold, threshold_scale) {
                prop_assert_eq!(Some(small), roots.compare_big(threshold, threshold_scale));
            }
        }

        #[test]
        fn rounding_agrees_with_integer_roots(
            u0 in -99_999_i64..100_000,
            v0 in -99_999_i64..100_000,
            u1 in -99_999_i64..100_000,
            v1 in -99_999_i64..100_000,
            scale in 0_u8..=3,
        ) {
            let at = |m: i64| Decimal::new(m, scale).unwrap();
            let zero = Decimal::new(0, 0).unwrap();
            let found = radius_mismatch((at(u0), at(v0)), (at(u1), at(v1)), (zero, zero), zero);
            let square = |a: i64, b: i64| u128::from((a * a + b * b).unsigned_abs());
            if let Some(expected) = reference(square(u0, v0), square(u1, v1), u32::from(scale)) {
                if square(u0, v0) == square(u1, v1) {
                    prop_assert_eq!(found, None);
                } else {
                    prop_assert_eq!(found, Some(expected));
                }
            }
        }

        /// The floating-point shortcut never changes the answer: radii near the
        /// tolerance, exactly at it (points on the axes) and far from 0.
        #[test]
        fn shortcut_agrees_with_exact(
            points in proptest::array::uniform6(-2_000_i64..2_000),
            offset in prop_oneof![Just(0_i64), 0_i64..1_000_000_000_000],
            scale in 0_u8..=4,
            tolerance in 0_i64..3_000,
            tolerance_scale in 0_u8..=4,
            on_axes in any::<bool>(),
        ) {
            let [mut su, mut sv, mut eu, mut ev, cu, cv] = points;
            if on_axes {
                // Radii |su| and |ev|: their difference is often the tolerance.
                (sv, eu) = (0, 0);
                su = su.abs();
                ev = ev.abs();
            }
            let at = |m: i64| Decimal::new(m + offset, scale).unwrap();
            let (start, end, centre) = ((at(su), at(sv)), (at(eu), at(ev)), (at(cu), at(cv)));
            let tolerance = Decimal::new(tolerance, tolerance_scale).unwrap();
            prop_assert_eq!(
                radius_mismatch(start, end, centre, tolerance),
                exact_radius_mismatch(start, end, centre, tolerance)
            );
        }
    }
}
