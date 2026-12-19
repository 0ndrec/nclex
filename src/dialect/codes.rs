//! The entries of a dialect's code tables (dialect specification, D-1.3 and
//! D-1.4).

use alloc::borrow::Cow;

use super::{AXIS_ORDER, AsciiSet, DialectError, DialectErrorKind};
use crate::modal::Effect;

/// The number of effect groups (D-1.4).
pub(crate) const GROUPS: usize = 14;

/// The names of the effect groups, in the order of D-1.4.
#[cfg(feature = "lint")]
pub(crate) const GROUP_NAMES: [&str; GROUPS] = [
    "motion",
    "plane",
    "distance",
    "compensation",
    "length compensation",
    "units",
    "feed mode",
    "speed",
    "axis words",
    "spindle",
    "coolant",
    "tool change",
    "program end",
    "axis clamp",
];

/// The group of the effects that say what the axis words of a block are when
/// they are not a move to the point they name (D-1.4).
pub(crate) const AXIS_WORDS: usize = 8;

/// The group of an effect, as an index in the order of D-1.4: motion, plane,
/// distance, compensation, length compensation, units, feed mode, speed, axis
/// words, spindle, coolant, tool change, program end, axis clamp.
pub(crate) const fn group(effect: Effect) -> usize {
    match effect {
        Effect::Motion(_) | Effect::CancelCycle => 0,
        Effect::Plane(_) => 1,
        Effect::Distance(_) => 2,
        Effect::Compensation(_) => 3,
        Effect::LengthCompensation(_) => 4,
        Effect::Units(_) => 5,
        Effect::FeedMode(_) => 6,
        Effect::SpeedMode(_) | Effect::SpeedLimit => 7,
        Effect::ReferenceReturn | Effect::NoMove | Effect::Call | Effect::SetPosition => AXIS_WORDS,
        Effect::Spindle(_) => 9,
        Effect::Coolant(_) => 10,
        Effect::ToolChange => 11,
        Effect::ProgramEnd => 12,
        Effect::AxisClamp(_) => 13,
    }
}

/// The effects of one code: at most one of each group (D-1.4), listed in the
/// order of the groups. Its effects change different parts of the state, so
/// the order in which they apply does not matter.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::modal::{Effect, Spindle};
///
/// let effects = Dialect::fanuc_mill().effects('M', 5);
/// assert_eq!(effects.len(), 1);
/// assert!(effects.contains(Effect::Spindle(Spindle::Stopped)));
/// assert!(Dialect::fanuc_mill().effects('M', 1).is_empty());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Effects([Option<Effect>; GROUPS]);

impl Effects {
    /// No effect.
    ///
    /// ```
    /// use nclex::dialect::Effects;
    ///
    /// assert!(Effects::NONE.is_empty());
    /// assert_eq!(Effects::NONE, Effects::default());
    /// ```
    pub const NONE: Self = Self([None; GROUPS]);

    /// These effects, each of a different group, for the tables of the
    /// built-in dialects; the tests of the data files check the groups.
    pub(crate) const fn of(effects: &[Effect]) -> Self {
        let mut slots = [None; GROUPS];
        let mut rest = effects;
        while let [effect, tail @ ..] = rest {
            if let Some((_, [slot, ..])) = slots.split_at_mut_checked(group(*effect)) {
                *slot = Some(*effect);
            }
            rest = tail;
        }
        Self(slots)
    }

    /// These effects and `effect`, which must be of a group not yet taken.
    fn with(self, effect: Effect) -> Result<Self, DialectErrorKind> {
        let mut slots = self.0;
        // Every group is below GROUPS, so the slot is always there.
        let Some(slot) = slots.get_mut(group(effect)) else {
            return Ok(self);
        };
        match *slot {
            Some(present) if present == effect => Err(DialectErrorKind::RepeatedEffect(effect)),
            Some(present) => Err(DialectErrorKind::ConflictingEffects(present, effect)),
            None => {
                *slot = Some(effect);
                Ok(Self(slots))
            }
        }
    }

    /// The effects, in the order of their groups.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::{Effect, Motion};
    ///
    /// let effects: Vec<_> = Dialect::fanuc_mill().effects('G', 1).iter().collect();
    /// assert_eq!(effects, [Effect::Motion(Motion::Linear)]);
    /// ```
    pub fn iter(&self) -> impl Iterator<Item = Effect> + use<> {
        self.0.into_iter().flatten()
    }

    /// The number of effects.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert_eq!(Dialect::fanuc_mill().effects('G', 0).len(), 1);
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.iter().flatten().count()
    }

    /// Whether there is no effect.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert!(Dialect::fanuc_mill().effects('G', 54).is_empty());
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// Whether `effect` is one of the effects.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::{Effect, Plane};
    ///
    /// let g18 = Dialect::fanuc_mill().effects('G', 18);
    /// assert!(g18.contains(Effect::Plane(Plane::ZX)));
    /// assert!(!g18.contains(Effect::Plane(Plane::XY)));
    /// ```
    #[must_use]
    pub fn contains(&self, effect: Effect) -> bool {
        self.0.get(group(effect)) == Some(&Some(effect))
    }
}

impl IntoIterator for Effects {
    type Item = Effect;
    type IntoIter = core::iter::Flatten<core::array::IntoIter<Option<Effect>, GROUPS>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter().flatten()
    }
}

/// A code a dialect knows (D-1.3): its effects, possibly none, an optional
/// description for people, and the axes it clamps or unclamps when it has an
/// effect of the axis clamp group.
///
/// ```
/// use nclex::dialect::{Code, Dialect};
/// use nclex::modal::{Effect, Spindle};
///
/// let end = Code::new()
///     .with_effect(Effect::Spindle(Spindle::Stopped))?
///     .with_effect(Effect::Coolant(false))?
///     .with_description("End of program")?;
/// let shop = Dialect::new("shop")?.with_code('M', "30".parse()?, end)?;
/// assert_eq!(shop.effects('M', 30).len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Code {
    effects: Effects,
    description: Option<Cow<'static, str>>,
    /// The axes an `axis-clamp` or `axis-unclamp` code acts on (D-1.3).
    clamp_axes: AsciiSet,
}

impl Code {
    /// A code without effects or description: known, and changing no state.
    ///
    /// ```
    /// use nclex::dialect::{Code, Dialect};
    ///
    /// let shop = Dialect::new("shop")?.with_code('G', "4".parse()?, Code::new())?;
    /// assert!(shop.code('G', "4".parse()?).is_some());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn new() -> Self {
        Self {
            effects: Effects::NONE,
            description: None,
            clamp_axes: AsciiSet::EMPTY,
        }
    }

    /// A code with these effects and description, for the built-in tables.
    pub(crate) const fn of(effects: Effects, description: Option<&'static str>) -> Self {
        Self {
            effects,
            description: match description {
                Some(text) => Some(Cow::Borrowed(text)),
                None => None,
            },
            clamp_axes: AsciiSet::EMPTY,
        }
    }

    /// Adds an effect.
    ///
    /// ```
    /// use nclex::dialect::{Code, DialectErrorKind};
    /// use nclex::modal::{Effect, Spindle};
    ///
    /// let stop = Code::new().with_effect(Effect::Spindle(Spindle::Stopped))?;
    /// let error = stop.with_effect(Effect::Spindle(Spindle::Clockwise)).unwrap_err();
    /// assert!(matches!(error.kind(), DialectErrorKind::ConflictingEffects(..)));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`RepeatedEffect`](DialectErrorKind::RepeatedEffect) if the code has
    /// this effect, [`ConflictingEffects`](DialectErrorKind::ConflictingEffects)
    /// if it has another effect of the same group.
    pub fn with_effect(mut self, effect: Effect) -> Result<Self, DialectError> {
        self.effects = self.effects.with(effect).map_err(DialectError::new)?;
        Ok(self)
    }

    /// Sets the description: one line of 1 to 80 characters, without control
    /// characters.
    ///
    /// ```
    /// use nclex::dialect::Code;
    ///
    /// let dwell = Code::new().with_description("Dwell")?;
    /// assert_eq!(dwell.description(), Some("Dwell"));
    /// assert!(Code::new().with_description("").is_err());
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidDescription`](DialectErrorKind::InvalidDescription) if the
    /// text is empty, longer than 80 characters or has a control character.
    pub fn with_description(
        mut self,
        description: impl Into<Cow<'static, str>>,
    ) -> Result<Self, DialectError> {
        let description = description.into();
        let length = description.chars().count();
        if length == 0 || length > 80 || description.chars().any(char::is_control) {
            return Err(DialectError::new(DialectErrorKind::InvalidDescription));
        }
        self.description = Some(description);
        Ok(self)
    }

    /// Sets the axes the code clamps or unclamps (D-1.3), in either case, in
    /// place of those given before; none takes them away. A dialect takes a
    /// code with clamp axes exactly when it has an effect of the axis clamp
    /// group, and its clamp axes are axes of the dialect (D-2.4).
    ///
    /// ```
    /// use nclex::dialect::{Code, DialectErrorKind};
    /// use nclex::modal::Effect;
    ///
    /// let m10 = Code::new().with_effect(Effect::AxisClamp(true))?.with_clamp_axes(['c', 'B'])?;
    /// assert_eq!(m10.clamp_axes().collect::<String>(), "BC");
    /// let error = Code::new().with_clamp_axes(['B', 'b']).unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::RepeatedItem('B'));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidAxis`](DialectErrorKind::InvalidAxis) unless every axis is an
    /// ASCII letter; [`RepeatedItem`](DialectErrorKind::RepeatedItem) if one
    /// is given twice, in either case.
    pub fn with_clamp_axes(
        mut self,
        axes: impl IntoIterator<Item = char>,
    ) -> Result<Self, DialectError> {
        let mut set = AsciiSet::EMPTY;
        for axis in axes {
            let b = match u8::try_from(axis) {
                Ok(b) if b.is_ascii_alphabetic() => b.to_ascii_uppercase(),
                _ => return Err(DialectError::new(DialectErrorKind::InvalidAxis(axis))),
            };
            if set.contains(b) {
                return Err(DialectError::new(DialectErrorKind::RepeatedItem(
                    char::from(b),
                )));
            }
            set = set.with(b);
        }
        self.clamp_axes = set;
        Ok(self)
    }

    /// The axes the code clamps or unclamps (D-1.3), in the conventional order
    /// `X Y Z A B C U V W` and then alphabetically, as
    /// [`Dialect::axes`](super::Dialect::axes) gives axes; none for a code
    /// without an effect of the axis clamp group.
    ///
    /// ```
    /// use nclex::dialect::Code;
    ///
    /// let code = Code::new().with_clamp_axes("CBX".chars())?;
    /// assert_eq!(code.clamp_axes().collect::<String>(), "XBC");
    /// assert_eq!(Code::new().clamp_axes().count(), 0);
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    pub fn clamp_axes(&self) -> impl Iterator<Item = char> + use<> {
        let set = self.clamp_axes;
        AXIS_ORDER
            .iter()
            .copied()
            .chain((b'A'..=b'Z').filter(|b| !AXIS_ORDER.contains(b)))
            .filter(move |&b| set.contains(b))
            .map(char::from)
    }

    /// The clamp axes as a set, for the checks of the dialect.
    pub(super) const fn clamp_axis_set(&self) -> AsciiSet {
        self.clamp_axes
    }

    /// Whether the code has an effect of the axis clamp group.
    pub(crate) fn clamps(&self) -> bool {
        self.effects
            .iter()
            .any(|effect| matches!(effect, Effect::AxisClamp(_)))
    }

    /// The effects, in the order of their groups.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::{Effect, Motion};
    ///
    /// let g0 = Dialect::fanuc_mill().code('G', "0".parse()?).unwrap().effects();
    /// assert_eq!(g0.iter().collect::<Vec<_>>(), [Effect::Motion(Motion::Rapid)]);
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
    #[must_use]
    pub const fn effects(&self) -> Effects {
        self.effects
    }

    /// The description, if the code has one.
    ///
    /// ```
    /// use nclex::dialect::{Code, Dialect};
    ///
    /// let shop = Dialect::new("shop")?
    ///     .with_code('G', "4".parse()?, Code::new().with_description("Dwell")?)?;
    /// let g4 = shop.code('G', "4".parse()?).unwrap();
    /// assert_eq!(g4.description(), Some("Dwell"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }
}
