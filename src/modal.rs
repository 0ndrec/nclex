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
//! assert!(fanuc.effects('G', 2).contains(Effect::Motion(Motion::ArcClockwise)));
//! assert!(fanuc.effects('G', 18).contains(Effect::Plane(Plane::ZX)));
//! assert!(fanuc.effects('G', 54).is_empty());
//! ```

/// What a G or M code does.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Spindle};
///
/// let effects: Vec<_> = Dialect::haas_mill()
///     .codes()
///     .filter(|(_, _, entry)| entry.effects().contains(Effect::Spindle(Spindle::Stopped)))
///     .map(|(address, code, _)| format!("{address}{code}"))
///     .collect();
/// assert_eq!(effects, ["M5", "M6", "M16", "M19", "M30", "M89"]);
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
    /// Sets tool length compensation.
    LengthCompensation(LengthCompensation),
    /// Sets the units of the program.
    Units(Units),
    /// Sets the feed mode.
    FeedMode(FeedMode),
    /// Sets what the speed word is: revolutions per minute or a surface
    /// speed (`G97`, `G96`).
    SpeedMode(SpeedMode),
    /// The speed word of the block is the highest spindle speed the control
    /// allows, not the speed (`G50 S3000` on a Fanuc lathe); in its block
    /// only.
    SpeedLimit,
    /// Returns to a reference position, or moves in machine coordinates: the
    /// axes of the block end at positions the program does not state.
    ReferenceReturn,
    /// The axis words of the block are arguments or settings, such as the
    /// time of a dwell or the values of offsets: no axis moves.
    NoMove,
    /// Calls a macro or subprogram that nclex does not follow: the axis words
    /// of the block are its arguments, and every axis position is unknown
    /// after the block.
    Call,
    /// The axis words of the block give the current position new
    /// coordinates, whatever the distance mode, without a move.
    SetPosition,
    /// Starts or stops the spindle.
    Spindle(Spindle),
    /// Turns coolant on (`true`) or off.
    Coolant(bool),
    /// Changes the tool: the tool of the last tool word goes into the
    /// spindle. It changes no state; lint reads it (`tool-not-changed`).
    ToolChange,
    /// Ends the program. It changes no state; lint reads it
    /// (`missing-program-end`).
    ProgramEnd,
    /// Clamps (`true`) or unclamps the code's clamp axes, as a brake holds a
    /// tilting table or a rotary axis (`M10`, `M11` on many machines); lint
    /// reports a move of a clamped axis (`clamped-axis-moves`). From 0.7.1.
    ///
    /// ```
    /// use nclex::dialect::{Code, Dialect};
    /// use nclex::modal::Effect;
    ///
    /// let m10 = Code::new().with_effect(Effect::AxisClamp(true))?.with_clamp_axes(['B'])?;
    /// let shop = Dialect::fanuc_mill().with_code('M', "10".parse()?, m10)?;
    /// assert!(shop.effects('M', 10).contains(Effect::AxisClamp(true)));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    AxisClamp(bool),
}

/// A motion mode.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Motion};
///
/// let fanuc = Dialect::fanuc_mill();
/// assert!(fanuc.effects('G', 0).contains(Effect::Motion(Motion::Rapid)));
/// assert!(fanuc.effects('G', 83).contains(Effect::Motion(Motion::Cycle(83))));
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
/// assert!(Dialect::fanuc_mill().effects('G', 19).contains(Effect::Plane(Plane::YZ)));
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
/// assert!(fanuc.effects('G', 90).contains(Effect::Distance(Distance::Absolute)));
/// assert!(fanuc.effects('G', 91).contains(Effect::Distance(Distance::Incremental)));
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
/// assert!(Dialect::fanuc_mill().effects('G', 41).contains(Effect::Compensation(Compensation::Left)));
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

/// Tool length compensation.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, LengthCompensation};
///
/// let fanuc = Dialect::fanuc_mill();
/// assert!(fanuc.effects('G', 43).contains(Effect::LengthCompensation(LengthCompensation::Positive)));
/// assert!(fanuc.effects('G', 49).contains(Effect::LengthCompensation(LengthCompensation::Off)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LengthCompensation {
    /// No compensation (`G49`).
    Off,
    /// The offset is added to the tool's positions (`G43`).
    Positive,
    /// The offset is subtracted (`G44`).
    Negative,
}

/// The units of a program.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Units};
///
/// assert!(Dialect::fanuc_mill().effects('G', 20).contains(Effect::Units(Units::Inch)));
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
/// assert!(Dialect::fanuc_turn().effects('G', 99).contains(Effect::FeedMode(FeedMode::PerRevolution)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FeedMode {
    /// Distance per minute (`G94`).
    PerMinute,
    /// Distance per spindle revolution (`G95`).
    PerRevolution,
}

/// What the speed word is (state specification, M-2.5).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, SpeedMode};
///
/// let lathe = Dialect::fanuc_turn();
/// assert!(lathe.effects('G', 96).contains(Effect::SpeedMode(SpeedMode::Surface)));
/// assert!(lathe.effects('G', 97).contains(Effect::SpeedMode(SpeedMode::Rpm)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SpeedMode {
    /// The spindle speed in revolutions per minute (`G97`).
    Rpm,
    /// A surface speed, in metres or feet per minute, that the control keeps
    /// by changing the spindle speed as the tool moves (`G96`).
    Surface,
}

/// The spindle.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Spindle};
///
/// assert!(Dialect::fanuc_mill().effects('M', 3).contains(Effect::Spindle(Spindle::Clockwise)));
/// assert!(Dialect::fanuc_mill().effects('M', 30).contains(Effect::Spindle(Spindle::Stopped)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Spindle {
    /// Turning clockwise (`M3`).
    Clockwise,
    /// Turning counter-clockwise (`M4`).
    CounterClockwise,
    /// Not turning (`M5`, and after `M2`, `M19`, `M30`).
    Stopped,
}
