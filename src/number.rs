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

/// Mantissas are below this in magnitude: 18 digits.
const LIMIT: i64 = 1_000_000_000_000_000_000;

/// `10^scale`; `scale` is at most [`MAX_DIGITS`], so it fits.
fn pow10(scale: u8) -> i64 {
    10_i64.pow(u32::from(scale))
}

/// A small text buffer on the stack: by default enough for any printed
/// [`Decimal`] (at most 21 bytes).
pub(crate) struct StackText<const N: usize = 32> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> StackText<N> {
    pub(crate) const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        core::str::from_utf8(self.bytes.get(..self.len)?).ok()
    }
}

impl<const N: usize> fmt::Write for StackText<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.len + s.len();
        self.bytes
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

/// `10^k` for `k` up to [`MAX_DIGITS`], each exact in `f64`.
const POW10_F64: [f64; 19] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18,
];

/// The largest integer below which every integer is exact in `f64`.
const F64_EXACT: u128 = 1 << 53;

/// `±mantissa × 10^exponent` correctly rounded, when the mantissa and the power
/// of ten are both exact in `f64` (one IEEE multiplication or division, Clinger's
/// fast path); `None` otherwise.
pub(crate) fn exact_f64(negative: bool, mantissa: u128, exponent: i32) -> Option<f64> {
    if mantissa > F64_EXACT {
        return None;
    }
    let power = *POW10_F64.get(usize::try_from(exponent.unsigned_abs()).ok()?)?;
    #[allow(clippy::cast_precision_loss, reason = "the mantissa is exact in f64")]
    let value = mantissa as f64;
    let value = if exponent < 0 {
        value / power
    } else {
        value * power
    };
    Some(if negative { -value } else { value })
}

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
        if scale > MAX_DIGITS || mantissa <= -LIMIT || mantissa >= LIMIT {
            return None;
        }
        Some(Self { mantissa, scale })
    }

    /// A decimal from parts that came from a valid decimal, for the program
    /// store; out-of-range parts give a wrong value, never undefined behaviour.
    pub(crate) const fn from_valid_parts(mantissa: i64, scale: u8) -> Self {
        Self { mantissa, scale }
    }

    /// The same value without trailing zeros in its fraction: `1.50` gives
    /// `1.5`, `2.0` gives `2`. Equal values give the same parts.
    pub(crate) const fn without_trailing_zeros(self) -> Self {
        let (mut mantissa, mut scale) = (self.mantissa, self.scale);
        while scale > 0 && mantissa % 10 == 0 {
            mantissa /= 10;
            scale -= 1;
        }
        Self { mantissa, scale }
    }

    /// The digits of the value as an integer, sign included.
    ///
    /// ```
    /// use nclex::number::Decimal;
    ///
    /// let d: Decimal = "-12.50".parse()?;
    /// assert_eq!(d.mantissa(), -1250);
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
    #[must_use]
    pub const fn mantissa(self) -> i64 {
        self.mantissa
    }

    /// The number of fraction digits.
    ///
    /// ```
    /// use nclex::number::Decimal;
    ///
    /// let d: Decimal = "-12.50".parse()?;
    /// assert_eq!(d.scale(), 2);
    /// assert_eq!("7.".parse::<Decimal>()?.scale(), 0);
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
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
    pub fn is_integer(self) -> bool {
        self.mantissa % pow10(self.scale) == 0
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
    pub fn to_i64(self) -> Option<i64> {
        let unit = pow10(self.scale);
        (self.mantissa % unit == 0).then(|| self.mantissa / unit)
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
        // A mantissa and a power of ten that are both exact give a correctly
        // rounded quotient (one IEEE division).
        let magnitude = u128::from(self.mantissa.unsigned_abs());
        if let Some(value) = exact_f64(self.mantissa < 0, magnitude, -i32::from(self.scale)) {
            return value;
        }
        // Otherwise through the decimal text, so the result is correctly rounded;
        // the text is at most 21 bytes and stays on the stack.
        let mut text = StackText::<32>::new();
        let parsed = fmt::write(&mut text, format_args!("{self}"))
            .ok()
            .and_then(|()| text.as_str())
            .and_then(|s| s.parse().ok());
        parsed.unwrap_or(f64::NAN)
    }

    /// The exact sum, with the larger of the two scales, or `None` when it has
    /// more than [`MAX_DIGITS`] digits.
    ///
    /// ```
    /// use nclex::number::Decimal;
    ///
    /// let sum = "1.5".parse::<Decimal>()?.checked_add("0.25".parse()?);
    /// assert_eq!(sum.map(|v| v.to_string()).as_deref(), Some("1.75"));
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
    #[must_use]
    pub fn checked_add(self, other: Self) -> Option<Self> {
        let scale = self.scale.max(other.scale);
        let widen = |value: Self| value.mantissa.checked_mul(pow10(scale - value.scale));
        let mantissa = widen(self)?.checked_add(widen(other)?)?;
        Self::new(mantissa, scale)
    }
}

impl FromStr for Decimal {
    type Err = ParseDecimalError;

    /// Parses `[+|-](digits[.[digits]] | .digits)` in ASCII, with nothing before
    /// or after.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let error = |kind| Err(ParseDecimalError { kind });
        let bytes = text.as_bytes();
        let (negative, unsigned) = match bytes.split_first() {
            Some((b'-', rest)) => (true, rest),
            Some((b'+', rest)) => (false, rest),
            _ => (false, bytes),
        };
        let mut halves = unsigned.splitn(2, |&b| b == b'.');
        let integer = halves.next().unwrap_or_default();
        let fraction = halves.next().unwrap_or_default();
        let all_digits = |part: &[u8]| part.iter().all(u8::is_ascii_digit);
        if integer.len() + fraction.len() == 0 || !all_digits(integer) || !all_digits(fraction) {
            return error(DecimalErrorKind::Invalid);
        }
        let Ok(scale) = u8::try_from(fraction.len()) else {
            return error(DecimalErrorKind::OutOfRange);
        };
        // Below LIMIT before each step, so `× 10 + 9` stays below 10^19 < u64::MAX.
        let mut magnitude: u64 = 0;
        for &digit in integer.iter().chain(fraction) {
            magnitude = magnitude * 10 + u64::from(digit - b'0');
            if magnitude >= LIMIT.unsigned_abs() {
                return error(DecimalErrorKind::OutOfRange);
            }
        }
        let Ok(magnitude) = i64::try_from(magnitude) else {
            return error(DecimalErrorKind::OutOfRange);
        };
        let mantissa = if negative { -magnitude } else { magnitude };
        Self::new(mantissa, scale).map_or_else(|| error(DecimalErrorKind::OutOfRange), Ok)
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
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        if self.scale == other.scale {
            return self.mantissa.cmp(&other.mantissa);
        }
        // Bring both to the larger scale; |mantissa| < 10^18 and the factor is at
        // most 10^18, so the products fit in i128.
        let scale = self.scale.max(other.scale);
        let widen = |v: &Self| i128::from(v.mantissa) * 10_i128.pow(u32::from(scale - v.scale));
        widen(self).cmp(&widen(other))
    }
}

impl Hash for Decimal {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Equal values hash equally.
        let shortest = self.without_trailing_zeros();
        (shortest.mantissa, shortest.scale).hash(state);
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.mantissa < 0 { "-" } else { "" };
        let magnitude = self.mantissa.unsigned_abs();
        if self.scale == 0 {
            return write!(f, "{sign}{magnitude}");
        }
        let unit = 10_u64.pow(u32::from(self.scale));
        let width = usize::from(self.scale);
        write!(f, "{sign}{}.{:0width$}", magnitude / unit, magnitude % unit)
    }
}

impl fmt::Debug for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Decimal({self})")
    }
}

/// Why text could not be parsed as a [`Decimal`].
///
/// ```
/// use nclex::number::Decimal;
///
/// let error = "1.2.3".parse::<Decimal>().unwrap_err();
/// assert_eq!(error.to_string(), "invalid decimal number");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDecimalError {
    kind: DecimalErrorKind,
}

impl ParseDecimalError {
    /// What was wrong with the text.
    ///
    /// ```
    /// use nclex::number::{Decimal, DecimalErrorKind};
    ///
    /// let error = "x".parse::<Decimal>().unwrap_err();
    /// assert_eq!(error.kind(), DecimalErrorKind::Invalid);
    /// ```
    #[must_use]
    pub const fn kind(&self) -> DecimalErrorKind {
        self.kind
    }
}

/// The kind of a [`ParseDecimalError`].
///
/// ```
/// use nclex::number::{Decimal, DecimalErrorKind};
///
/// let error = "1234567890.1234567890".parse::<Decimal>().unwrap_err();
/// assert_eq!(error.kind(), DecimalErrorKind::OutOfRange);
/// ```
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
