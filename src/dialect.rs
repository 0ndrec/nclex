//! Controller dialects: the syntax differences between NC controls, as data.
//!
//! A [`Dialect`] tells the lexer which comment forms exist, which character marks
//! block skip, which characters delimit a program and which address numbers
//! blocks, and tells the line facts which addresses are axes. Five dialects are
//! built in; others are built from [`Dialect::new`] or, with the `serde`
//! feature, loaded from TOML.

use alloc::borrow::Cow;
use core::fmt;

#[cfg(feature = "serde")]
mod file;

/// The syntax of one family of NC controls.
///
/// # Examples
///
/// ```
/// use nclex::dialect::Dialect;
///
/// let fanuc = Dialect::fanuc_mill();
/// assert!(fanuc.paren_comments());
/// assert!(!Dialect::siemens_iso().paren_comments());
///
/// let shop = Dialect::new("shop").with_program_delimiters(['%', '$'])?;
/// assert!(shop.is_program_delimiter('$'));
/// # Ok::<(), nclex::dialect::DialectError>(())
/// ```
///
/// # Files
///
/// With the `serde` feature, dialects serialise to and from TOML, JSON or any
/// other serde format. The fields are those of
/// [nctab](https://github.com/0ndrec/nctab) machine profiles; only `id` is
/// required, the others default to [`generic_iso`](Self::generic_iso), and keys
/// this crate does not use are ignored.
///
/// ```toml
/// id = "shop-mill"
/// comment = [";", "()"]        # comment forms: ";" to end of line, "()" in parentheses
/// program_delimiters = ["%"]
/// skip_address = "/"           # "" for no block skip
/// block_number = "N"
/// axes = ["X", "Y", "Z", "B"]
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "file::DialectFile", into = "file::DialectFile")
)]
pub struct Dialect {
    name: Cow<'static, str>,
    paren_comments: bool,
    semicolon_comments: bool,
    skip_mark: Option<u8>,
    program_delimiters: AsciiSet,
    block_address: u8,
    axes: AsciiSet,
}

impl Dialect {
    /// The names of the built-in dialects, for [`Dialect::built_in`].
    pub const BUILT_IN: [&'static str; 5] = [
        "fanuc-mill",
        "fanuc-turn",
        "haas-mill",
        "siemens-iso",
        "generic-iso",
    ];

    /// A dialect with the given name and the values of
    /// [`generic_iso`](Self::generic_iso), to be changed with the `with_` methods.
    #[must_use]
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self::generic_iso().named(name.into())
    }

    fn named(mut self, name: Cow<'static, str>) -> Self {
        self.name = name;
        self
    }

    /// The built-in dialect with this name, if there is one.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert_eq!(Dialect::built_in("fanuc-turn"), Some(Dialect::fanuc_turn()));
    /// assert_eq!(Dialect::built_in("unknown"), None);
    /// ```
    #[must_use]
    pub fn built_in(name: &str) -> Option<Self> {
        match name {
            "fanuc-mill" => Some(Self::fanuc_mill()),
            "fanuc-turn" => Some(Self::fanuc_turn()),
            "haas-mill" => Some(Self::haas_mill()),
            "siemens-iso" => Some(Self::siemens_iso()),
            "generic-iso" => Some(Self::generic_iso()),
            _ => None,
        }
    }

    /// Fanuc milling controls (0i, 30i and compatibles); axes `X Y Z A B C`.
    #[must_use]
    pub fn fanuc_mill() -> Self {
        Self::iso(Cow::Borrowed("fanuc-mill"), MILL_AXES)
    }

    /// Fanuc turning controls; axes `X Y Z B C U W`.
    #[must_use]
    pub fn fanuc_turn() -> Self {
        Self::iso(Cow::Borrowed("fanuc-turn"), AsciiSet::letters(b"XYZBCUW"))
    }

    /// Haas mills; axes `X Y Z A B C`.
    #[must_use]
    pub fn haas_mill() -> Self {
        Self::iso(Cow::Borrowed("haas-mill"), MILL_AXES)
    }

    /// Siemens Sinumerik in ISO mode: `;` comments only; axes `X Y Z A B C`.
    #[must_use]
    pub fn siemens_iso() -> Self {
        Self::iso(Cow::Borrowed("siemens-iso"), MILL_AXES).with_paren_comments(false)
    }

    /// Plain ISO 6983 with the common extensions: `( )` and `;` comments, `/`
    /// block skip, `%` delimiters, `N` block numbers, axes `X Y Z A B C U V W`.
    #[must_use]
    pub fn generic_iso() -> Self {
        Self::iso(Cow::Borrowed("generic-iso"), AsciiSet::letters(AXIS_ORDER))
    }

    const fn iso(name: Cow<'static, str>, axes: AsciiSet) -> Self {
        Self {
            name,
            paren_comments: true,
            semicolon_comments: true,
            skip_mark: Some(b'/'),
            program_delimiters: AsciiSet::EMPTY.with(b'%'),
            block_address: b'N',
            axes,
        }
    }

    /// The dialect's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether `( … )` is a comment.
    #[must_use]
    pub const fn paren_comments(&self) -> bool {
        self.paren_comments
    }

    /// Whether `;` starts a comment that runs to the end of the line.
    #[must_use]
    pub const fn semicolon_comments(&self) -> bool {
        self.semicolon_comments
    }

    /// The block-skip character, if the dialect has block skip.
    #[must_use]
    pub fn skip_mark(&self) -> Option<char> {
        self.skip_mark.map(char::from)
    }

    /// The characters that delimit a program, in ascending order.
    pub fn program_delimiters(&self) -> impl Iterator<Item = char> + '_ {
        self.program_delimiters.chars()
    }

    /// Whether `c` delimits a program.
    #[must_use]
    pub fn is_program_delimiter(&self, c: char) -> bool {
        u8::try_from(c).is_ok_and(|b| self.program_delimiters.contains(b))
    }

    /// The skip mark as a byte, for the lexer.
    pub(crate) const fn skip_byte(&self) -> Option<u8> {
        self.skip_mark
    }

    /// Whether the byte delimits a program, for the lexer.
    pub(crate) const fn is_delimiter_byte(&self, b: u8) -> bool {
        self.program_delimiters.contains(b)
    }

    /// The address letter of block numbers, in upper case.
    #[must_use]
    pub fn block_address(&self) -> char {
        char::from(self.block_address)
    }

    /// The addresses of axis words, in the conventional order `X Y Z A B C U V
    /// W` and then alphabetically.
    pub fn axes(&self) -> impl Iterator<Item = char> + '_ {
        AXIS_ORDER
            .iter()
            .copied()
            .chain((b'A'..=b'Z').filter(|b| !AXIS_ORDER.contains(b)))
            .filter(|&b| self.axes.contains(b))
            .map(char::from)
    }

    /// Whether `address` (in either case) is an axis address.
    #[must_use]
    pub fn is_axis(&self, address: char) -> bool {
        u8::try_from(address).is_ok_and(|b| self.axes.contains(b.to_ascii_uppercase()))
    }

    /// Sets whether `( … )` is a comment.
    #[must_use]
    pub fn with_paren_comments(mut self, enabled: bool) -> Self {
        self.paren_comments = enabled;
        self
    }

    /// Sets whether `;` starts a comment.
    #[must_use]
    pub fn with_semicolon_comments(mut self, enabled: bool) -> Self {
        self.semicolon_comments = enabled;
        self
    }

    /// Sets the block-skip character, or removes block skip with `None`.
    ///
    /// # Errors
    ///
    /// [`InvalidMark`](DialectErrorKind::InvalidMark) unless the mark is ASCII
    /// punctuation other than `#`, `[`, `]`, `+`, `-`, `.`, `(`, `)` and `;`;
    /// [`ConflictingMark`](DialectErrorKind::ConflictingMark) if it is a program
    /// delimiter.
    pub fn with_skip_mark(mut self, mark: Option<char>) -> Result<Self, DialectError> {
        self.skip_mark = match mark {
            None => None,
            Some(c) => {
                let b = validate_mark(c)?;
                if self.program_delimiters.contains(b) {
                    return Err(DialectError::new(DialectErrorKind::ConflictingMark(c)));
                }
                Some(b)
            }
        };
        Ok(self)
    }

    /// Sets the program delimiters.
    ///
    /// # Errors
    ///
    /// [`InvalidMark`](DialectErrorKind::InvalidMark) as for
    /// [`with_skip_mark`](Self::with_skip_mark);
    /// [`ConflictingMark`](DialectErrorKind::ConflictingMark) if one is the
    /// block-skip character.
    pub fn with_program_delimiters(
        mut self,
        delimiters: impl IntoIterator<Item = char>,
    ) -> Result<Self, DialectError> {
        let mut set = AsciiSet::EMPTY;
        for c in delimiters {
            let b = validate_mark(c)?;
            if self.skip_mark == Some(b) {
                return Err(DialectError::new(DialectErrorKind::ConflictingMark(c)));
            }
            set = set.with(b);
        }
        self.program_delimiters = set;
        Ok(self)
    }

    /// Sets the address letter of block numbers; it is stored in upper case.
    ///
    /// # Errors
    ///
    /// [`InvalidAddress`](DialectErrorKind::InvalidAddress) unless the address is
    /// an ASCII letter.
    pub fn with_block_address(mut self, address: char) -> Result<Self, DialectError> {
        match u8::try_from(address) {
            Ok(b) if b.is_ascii_alphabetic() => {
                self.block_address = b.to_ascii_uppercase();
                Ok(self)
            }
            _ => Err(DialectError::new(DialectErrorKind::InvalidAddress(address))),
        }
    }

    /// Sets the addresses of axis words; they are stored in upper case.
    ///
    /// # Errors
    ///
    /// [`InvalidAxis`](DialectErrorKind::InvalidAxis) unless every address is
    /// an ASCII letter.
    pub fn with_axes(mut self, axes: impl IntoIterator<Item = char>) -> Result<Self, DialectError> {
        let mut set = AsciiSet::EMPTY;
        for address in axes {
            match u8::try_from(address) {
                Ok(b) if b.is_ascii_alphabetic() => set = set.with(b.to_ascii_uppercase()),
                _ => return Err(DialectError::new(DialectErrorKind::InvalidAxis(address))),
            }
        }
        self.axes = set;
        Ok(self)
    }
}

impl Default for Dialect {
    /// [`Dialect::generic_iso`].
    fn default() -> Self {
        Self::generic_iso()
    }
}

/// The conventional order of axis addresses (ISO 841), and the axes of
/// [`Dialect::generic_iso`].
const AXIS_ORDER: &[u8; 9] = b"XYZABCUVW";

/// The axes of the built-in milling dialects.
const MILL_AXES: AsciiSet = AsciiSet::letters(b"XYZABC");

/// Checks that `c` can be a skip mark or program delimiter: ASCII punctuation
/// that no other lexical rule gives a meaning.
fn validate_mark(c: char) -> Result<u8, DialectError> {
    match u8::try_from(c) {
        Ok(b) if b.is_ascii_punctuation() && !b"#[]+-.();".contains(&b) => Ok(b),
        _ => Err(DialectError::new(DialectErrorKind::InvalidMark(c))),
    }
}

/// A set of ASCII bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct AsciiSet(u128);

impl AsciiSet {
    const EMPTY: Self = Self(0);

    const fn contains(self, b: u8) -> bool {
        b < 128 && self.0 & (1 << b) != 0
    }

    const fn with(self, b: u8) -> Self {
        if b < 128 { Self(self.0 | 1 << b) } else { self }
    }

    /// The set of these bytes.
    const fn letters(mut bytes: &[u8]) -> Self {
        let mut set = Self::EMPTY;
        while let [b, rest @ ..] = bytes {
            set = set.with(*b);
            bytes = rest;
        }
        set
    }

    fn chars(self) -> impl Iterator<Item = char> {
        (0..128_u8)
            .filter(move |&b| self.contains(b))
            .map(char::from)
    }
}

/// Why a dialect value was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectError {
    kind: DialectErrorKind,
}

impl DialectError {
    const fn new(kind: DialectErrorKind) -> Self {
        Self { kind }
    }

    /// What was wrong.
    #[must_use]
    pub const fn kind(&self) -> DialectErrorKind {
        self.kind
    }
}

/// The kind of a [`DialectError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DialectErrorKind {
    /// The character cannot be a skip mark or program delimiter.
    InvalidMark(char),
    /// The character is used both as the skip mark and as a program delimiter.
    ConflictingMark(char),
    /// The character cannot be a block-number address.
    InvalidAddress(char),
    /// The character cannot be an axis address.
    InvalidAxis(char),
}

impl fmt::Display for DialectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            DialectErrorKind::InvalidMark(c) => {
                write!(f, "{c:?} cannot be a skip mark or program delimiter")
            }
            DialectErrorKind::ConflictingMark(c) => {
                write!(f, "{c:?} is both the skip mark and a program delimiter")
            }
            DialectErrorKind::InvalidAddress(c) => {
                write!(f, "{c:?} cannot be a block-number address")
            }
            DialectErrorKind::InvalidAxis(c) => write!(f, "{c:?} cannot be an axis address"),
        }
    }
}

impl core::error::Error for DialectError {}
