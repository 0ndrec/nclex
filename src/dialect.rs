//! Controller dialects: the syntax differences between NC controls, as data.
//!
//! A [`Dialect`] tells the lexer which comment forms exist, which character marks
//! block skip, which characters delimit a program and which address numbers
//! blocks. Five dialects are built in; others are built from
//! [`Dialect::new`] or, later, loaded from TOML.

use alloc::borrow::Cow;
use core::fmt;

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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Dialect {
    name: Cow<'static, str>,
    paren_comments: bool,
    semicolon_comments: bool,
    skip_mark: Option<u8>,
    program_delimiters: AsciiSet,
    block_address: u8,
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
        Self::iso(name.into())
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
        let _ = name;
        None
    }

    /// Fanuc milling controls (0i, 30i and compatibles).
    #[must_use]
    pub fn fanuc_mill() -> Self {
        Self::iso(Cow::Borrowed("fanuc-mill"))
    }

    /// Fanuc turning controls.
    #[must_use]
    pub fn fanuc_turn() -> Self {
        Self::iso(Cow::Borrowed("fanuc-turn"))
    }

    /// Haas mills.
    #[must_use]
    pub fn haas_mill() -> Self {
        Self::iso(Cow::Borrowed("haas-mill"))
    }

    /// Siemens Sinumerik in ISO mode: `;` comments only.
    #[must_use]
    pub fn siemens_iso() -> Self {
        Self::iso(Cow::Borrowed("siemens-iso"))
    }

    /// Plain ISO 6983 with the common extensions: `( )` and `;` comments, `/`
    /// block skip, `%` delimiters, `N` block numbers.
    #[must_use]
    pub fn generic_iso() -> Self {
        Self::iso(Cow::Borrowed("generic-iso"))
    }

    fn iso(name: Cow<'static, str>) -> Self {
        Self {
            name,
            paren_comments: false,
            semicolon_comments: false,
            skip_mark: None,
            program_delimiters: AsciiSet::EMPTY,
            block_address: b'N',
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

    /// The address letter of block numbers, in upper case.
    #[must_use]
    pub fn block_address(&self) -> char {
        char::from(self.block_address)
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
        self.skip_mark = mark.and_then(|c| u8::try_from(c).ok());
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
            if let Ok(b) = u8::try_from(c) {
                set.insert(b);
            }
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
        self.block_address = u8::try_from(address).unwrap_or(b'N');
        Ok(self)
    }
}

impl Default for Dialect {
    /// [`Dialect::generic_iso`].
    fn default() -> Self {
        Self::generic_iso()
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

    fn insert(&mut self, b: u8) {
        if b < 128 {
            self.0 |= 1 << b;
        }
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
        }
    }
}

impl core::error::Error for DialectError {}
