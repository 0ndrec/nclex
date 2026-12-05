//! Exact fixed-point decimal numbers.
//!
//! NC values are decimals as written: `X10.5` means ten and a half, not the
//! nearest binary fraction. [`Decimal`] stores a value as an integer mantissa and
//! a count of fraction digits, so parsing, comparing and printing never round.

use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::str::FromStr;

/// The largest number of fraction digits, and of significant digits, a
/// [`Decimal`] holds.
pub const MAX_DIGITS: u8 = 18;

/// An exact decimal number: `mantissa × 10^-scale`.
///
/// The scale is the number of fraction digits as written, so `10.500` has
/// mantissa `10500` and scale `3`, and prints as `10.500`. Comparison, equality
/// and hashing use the numeric value: `10.5 == 10.500`.
///
/// Values have at most [`MAX_DIGITS`] significant digits and at most
/// [`MAX_DIGITS`] fraction digits.
///
/// # Examples
///
/// ```
/// use nclex::number::Decimal;
///
/// let value: Decimal = "010.500".parse()?;
/// assert_eq!((value.mantissa(), value.scale()), (10500, 3));
/// assert_eq!(value.to_string(), "10.500");
/// assert_eq!(value, "10.5".parse()?);
/// # Ok::<(), nclex::number::ParseDecimalError>(())
/// ```
#[derive(Clone, Copy)]
pub struct Decimal {
    mantissa: i64,
    scale: u8,
}

impl Decimal {
    /// Creates `mantissa × 10^-scale`, or `None` when the mantissa has more than
    /// [`MAX_DIGITS`] digits or the scale is above [`MAX_DIGITS`].
    ///
    /// ```
    /// use nclex::number::Decimal;
    ///
    /// assert_eq!(Decimal::new(-15, 1).map(|v| v.to_string()).as_deref(), Some("-1.5"));
    /// assert_eq!(Decimal::new(1, 19), None);
    /// ```
    #[must_use]
    pub const fn new(mantissa: i64, scale: u8) -> Option<Self> {
        let _ = (mantissa, scale);
        None
    }

    /// The digits of the value as an integer, sign included.
    #[must_use]
    pub const fn mantissa(self) -> i64 {
        self.mantissa
    }

    /// The number of fraction digits.
    #[must_use]
    pub const fn scale(self) -> u8 {
        self.scale
    }

    /// Whether the value is a whole number (`2`, `2.`, `2.000`).
    ///
    /// ```
    /// use nclex::number::Decimal;
    ///
    /// assert!("2.000".parse::<Decimal>()?.is_integer());
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
    #[must_use]
    pub const fn is_integer(self) -> bool {
        false
    }

    /// The value as an integer, or `None` if it has a fractional part.
    ///
    /// ```
    /// use nclex::number::Decimal;
    ///
    /// assert_eq!("10.".parse::<Decimal>()?.to_i64(), Some(10));
    /// assert_eq!("1.5".parse::<Decimal>()?.to_i64(), None);
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
    #[must_use]
    pub const fn to_i64(self) -> Option<i64> {
        None
    }

    /// The nearest `f64`, for geometry and display. Not exact.
    ///
    /// ```
    /// use nclex::number::Decimal;
    ///
    /// assert_eq!("-0.25".parse::<Decimal>()?.to_f64(), -0.25);
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
    #[must_use]
    pub fn to_f64(self) -> f64 {
        0.0
    }
}

impl FromStr for Decimal {
    type Err = ParseDecimalError;

    /// Parses `[+|-](digits[.[digits]] | .digits)` in ASCII, with nothing before
    /// or after.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let _ = text;
        Err(ParseDecimalError {
            kind: DecimalErrorKind::Invalid,
        })
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Decimal {}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        let _ = other;
        Ordering::Equal
    }
}

impl Hash for Decimal {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.mantissa.hash(state);
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.mantissa)
    }
}

impl fmt::Debug for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Decimal({self})")
    }
}

/// Why text could not be parsed as a [`Decimal`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDecimalError {
    kind: DecimalErrorKind,
}

impl ParseDecimalError {
    /// What was wrong with the text.
    #[must_use]
    pub const fn kind(&self) -> DecimalErrorKind {
        self.kind
    }
}

/// The kind of a [`ParseDecimalError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DecimalErrorKind {
    /// The text is not a decimal number.
    Invalid,
    /// The text is a number with more than [`MAX_DIGITS`] significant or
    /// fraction digits.
    OutOfRange,
}

impl fmt::Display for ParseDecimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            DecimalErrorKind::Invalid => "invalid decimal number",
            DecimalErrorKind::OutOfRange => "decimal number has more than 18 digits",
        })
    }
}

impl core::error::Error for ParseDecimalError {}
