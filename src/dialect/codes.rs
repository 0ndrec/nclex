//! The entries of a dialect's code tables (dialect specification, D-1.3 and
//! D-1.4).

use alloc::borrow::Cow;

use super::{DialectError, DialectErrorKind};
use crate::modal::Effect;

/// The number of effect groups (D-1.4).
pub(crate) const GROUPS: usize = 9;

/// The names of the effect groups, in the order of D-1.4.
#[cfg(feature = "lint")]
pub(crate) const GROUP_NAMES: [&str; GROUPS] = [
    "motion",
    "plane",
    "distance",
    "compensation",
    "units",
    "feed mode",
    "reference return",
    "spindle",
    "coolant",
];

/// The group of an effect, as an index in the order of D-1.4: motion, plane,
/// distance, compensation, units, feed mode, reference return, spindle,
/// coolant.
pub(crate) const fn group(effect: Effect) -> usize {
    match effect {
        Effect::Motion(_) | Effect::CancelCycle => 0,
        Effect::Plane(_) => 1,
        Effect::Distance(_) => 2,
        Effect::Compensation(_) => 3,
        Effect::Units(_) => 4,
        Effect::FeedMode(_) => 5,
        Effect::ReferenceReturn => 6,
        Effect::Spindle(_) => 7,
        Effect::Coolant(_) => 8,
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
/// assert!(Dialect::fanuc_mill().effects('M', 6).is_empty());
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
    /// assert!(Dialect::fanuc_mill().effects('G', 4).is_empty());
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

/// A code a dialect knows (D-1.3): its effects, possibly none, and an
/// optional description for people.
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

/// How the control changes tools (D-1.1): which lines of a program are tool
/// changes for lint (N-1.2).
///
/// ```
/// use nclex::dialect::{Dialect, ToolChange};
///
/// assert_eq!(Dialect::fanuc_mill().tool_change(), ToolChange::M6);
/// assert_eq!(Dialect::fanuc_turn().tool_change(), ToolChange::TWord);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ToolChange {
    /// `M6` changes to the tool a `T` word selected.
    M6,
    /// The `T` word alone changes the tool, as on lathes with a turret.
    TWord,
}
