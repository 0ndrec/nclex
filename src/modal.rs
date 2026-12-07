//! Modal values: what a G or M code does to the state of a control.
//!
//! A [`Dialect`](crate::dialect::Dialect) maps codes to [`Effect`]s (state
//! specification, M-1.1); the other types here are the values an effect sets.
//!
//! ```
//! use nclex::dialect::Dialect;
//! use nclex::modal::{Effect, Motion, Plane};
//!
//! let fanuc = Dialect::fanuc_mill();
//! assert_eq!(fanuc.effect('G', 2), Some(Effect::Motion(Motion::ArcClockwise)));
//! assert_eq!(fanuc.effect('G', 18), Some(Effect::Plane(Plane::ZX)));
//! assert_eq!(fanuc.effect('G', 54), None);
//! ```

/// What a G or M code does.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Spindle};
///
/// let effects: Vec<_> = Dialect::haas_mill()
///     .effects()
///     .filter(|&(_, _, effect)| effect == Effect::Spindle(Spindle::Stopped))
///     .map(|(address, code, _)| format!("{address}{code}"))
///     .collect();
/// assert_eq!(effects, ["M2", "M5", "M19", "M30"]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Effect {
    /// Sets the motion mode.
    Motion(Motion),
    /// Cancels a canned cycle: no motion mode is active afterwards.
    CancelCycle,
    /// Selects the plane of arcs.
    Plane(Plane),
    /// Sets the distance mode.
    Distance(Distance),
    /// Sets cutter radius compensation.
    Compensation(Compensation),
    /// Sets the units of the program.
    Units(Units),
    /// Sets the feed mode.
    FeedMode(FeedMode),
    /// Returns to a reference position, or moves in machine coordinates: the
    /// axes of the block end at positions the program does not state.
    ReferenceReturn,
    /// Starts or stops the spindle.
    Spindle(Spindle),
    /// Turns coolant on (`true`) or off.
    Coolant(bool),
}

/// A motion mode.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Motion};
///
/// let fanuc = Dialect::fanuc_mill();
/// assert_eq!(fanuc.effect('G', 0), Some(Effect::Motion(Motion::Rapid)));
/// assert_eq!(fanuc.effect('G', 83), Some(Effect::Motion(Motion::Cycle(83))));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Motion {
    /// Positioning at rapid traverse (`G0`).
    Rapid,
    /// Linear interpolation at the feed rate (`G1`).
    Linear,
    /// Circular interpolation, clockwise (`G2`).
    ArcClockwise,
    /// Circular interpolation, counter-clockwise (`G3`).
    ArcCounterClockwise,
    /// A canned cycle, with the number of the code that selected it (`G81` → 81).
    Cycle(u16),
}

/// The plane of circular interpolation, named by its first and second axis.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Plane};
///
/// assert_eq!(Dialect::fanuc_mill().effect('G', 19), Some(Effect::Plane(Plane::YZ)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Plane {
    /// The X–Y plane (`G17`); arc centres in `I J`.
    XY,
    /// The Z–X plane (`G18`); arc centres in `K I`.
    ZX,
    /// The Y–Z plane (`G19`); arc centres in `J K`.
    YZ,
}

impl Plane {
    /// The plane's first axis, second axis and normal axis.
    ///
    /// ```
    /// use nclex::modal::Plane;
    ///
    /// assert_eq!(Plane::ZX.axes(), ['Z', 'X', 'Y']);
    /// ```
    #[must_use]
    pub const fn axes(self) -> [char; 3] {
        match self {
            Self::XY => ['X', 'Y', 'Z'],
            Self::ZX => ['Z', 'X', 'Y'],
            Self::YZ => ['Y', 'Z', 'X'],
        }
    }

    /// The plane with this first and second axis, in upper case.
    ///
    /// ```
    /// use nclex::modal::Plane;
    ///
    /// assert_eq!(Plane::from_axes('Z', 'X'), Some(Plane::ZX));
    /// assert_eq!(Plane::from_axes('X', 'Z'), None);
    /// ```
    #[must_use]
    pub const fn from_axes(first: char, second: char) -> Option<Self> {
        match (first, second) {
            ('X', 'Y') => Some(Self::XY),
            ('Z', 'X') => Some(Self::ZX),
            ('Y', 'Z') => Some(Self::YZ),
            _ => None,
        }
    }
}

/// Whether coordinates are positions or distances from the current position.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Distance, Effect};
///
/// let fanuc = Dialect::fanuc_mill();
/// assert_eq!(fanuc.effect('G', 90), Some(Effect::Distance(Distance::Absolute)));
/// assert_eq!(fanuc.effect('G', 91), Some(Effect::Distance(Distance::Incremental)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Distance {
    /// Coordinates are positions (`G90`).
    Absolute,
    /// Coordinates are distances from the current position (`G91`).
    Incremental,
}

/// Cutter radius compensation.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Compensation, Effect};
///
/// assert_eq!(Dialect::fanuc_mill().effect('G', 41), Some(Effect::Compensation(Compensation::Left)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Compensation {
    /// No compensation (`G40`).
    Off,
    /// The tool stays left of the path (`G41`).
    Left,
    /// The tool stays right of the path (`G42`).
    Right,
}

/// The units of a program.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Units};
///
/// assert_eq!(Dialect::fanuc_mill().effect('G', 20), Some(Effect::Units(Units::Inch)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Units {
    /// Millimetres (`G21`).
    Millimetre,
    /// Inches (`G20`).
    Inch,
}

/// What the feed rate is measured per.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, FeedMode};
///
/// assert_eq!(Dialect::fanuc_turn().effect('G', 95), Some(Effect::FeedMode(FeedMode::PerRevolution)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeedMode {
    /// Distance per minute (`G94`).
    PerMinute,
    /// Distance per spindle revolution (`G95`).
    PerRevolution,
}

/// The spindle.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Spindle};
///
/// assert_eq!(Dialect::fanuc_mill().effect('M', 3), Some(Effect::Spindle(Spindle::Clockwise)));
/// assert_eq!(Dialect::fanuc_mill().effect('M', 30), Some(Effect::Spindle(Spindle::Stopped)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spindle {
    /// Turning clockwise (`M3`).
    Clockwise,
    /// Turning counter-clockwise (`M4`).
    CounterClockwise,
    /// Not turning (`M5`, and after `M2`, `M19`, `M30`).
    Stopped,
}
