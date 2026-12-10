//! Controller dialects: the syntax differences between NC controls, as data.
//!
//! A [`Dialect`] tells the lexer which comment forms exist, which character marks
//! block skip, which characters delimit a program and which address numbers
//! blocks, and tells the line facts which addresses are axes. Five dialects are
//! built in, each defined by a data file in the repository
//! (`data/dialects/<name>.toml`) that names a source for every code it knows;
//! others are built from [`Dialect::new`] or, with the `serde` feature, loaded
//! from TOML.

use alloc::borrow::Cow;
use core::fmt;

use crate::modal::Effect;
use crate::number::Decimal;

mod builtin;
mod codes;
#[cfg(feature = "serde")]
mod file;
#[cfg(feature = "serde")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
pub mod nctab;

pub use codes::{Code, Effects, ToolChange};
#[cfg(feature = "lint")]
pub(crate) use codes::{GROUP_NAMES, GROUPS, group};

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
/// let shop = Dialect::new("shop")?.with_program_delimiters(['%', '$'])?;
/// assert!(shop.is_program_delimiter('$'));
/// # Ok::<(), nclex::dialect::DialectError>(())
/// ```
///
/// # Files
///
/// With the `serde` feature, dialects are read from and written to TOML, JSON
/// or any other serde format, in nclex's own form, format 2 ([dialect
/// specification], section 3). A file either states every field or names a
/// built-in dialect and the revision of its data, and says only what differs:
///
/// ```toml
/// format = 2
/// name = "shop-vmc"
/// base = "fanuc-mill"
/// base_revision = 1
/// axes = ["X", "Y", "Z", "A"]      # replaces the base's list whole
///
/// [add.G]
/// "43.4" = { description = "Tool centre point control" }
///
/// [replace.M]
/// "30" = { effects = ["spindle-stop", "coolant-off"], description = "End of program" }
///
/// [remove]
/// G = ["15", "16"]
/// ```
///
/// A file that is ambiguous or contradicts itself is refused with a message
/// that names the key and the fix; nothing is ignored or repaired. A dialect
/// is always written in the complete form, every field and every code, so
/// that writing a dialect based on a built-in one freezes it.
///
/// A file without `format` is a file of nclex 0.3, nctab's machine profile
/// keys plus `arc_tolerance`; it is read with the nctab adapter
/// (`dialect::nctab`) as 0.3 read it, and a key nclex does not know is refused. This form is deprecated
/// and removed in 1.0: reading such a file and writing the dialect converts
/// it to format 2.
///
/// [dialect specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/dialect.md
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "file::AnyFile", into = "file::WrittenFile")
)]
pub struct Dialect {
    name: Cow<'static, str>,
    paren_comments: bool,
    semicolon_comments: bool,
    skip_mark: Option<u8>,
    program_delimiters: AsciiSet,
    block_address: u8,
    axes: AsciiSet,
    /// The known codes, sorted by address and value; addresses are `G` and
    /// `M`, values are in their shortest form.
    codes: Cow<'static, [Row]>,
    /// The addresses whose tables are complete (D-1.3): bit 0 `G`, bit 1 `M`.
    complete: u8,
    tool_change: ToolChange,
    addresses: WordAddresses,
    absolute_arc_centres: bool,
    arc_tolerance: Decimal,
    radius_tolerance: Decimal,
}

/// One known code.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Row {
    address: u8,
    code: Decimal,
    entry: Code,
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
    /// [`generic_iso`](Self::generic_iso), its code tables included, to be
    /// changed with the `with_` methods.
    ///
    /// A name is 1 to 64 characters from `a–z`, `0–9` and `-`, starting with a
    /// letter, and is not the name of a built-in dialect (dialect
    /// specification, D-1.2).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let shop = Dialect::new("shop")?.with_semicolon_comments(false);
    /// assert_eq!(shop.name(), "shop");
    /// // Everything else as in generic-iso.
    /// assert_eq!(shop.axes().collect::<String>(), "XYZABCUVW");
    /// assert!(shop.paren_comments() && !shop.semicolon_comments());
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidName`](DialectErrorKind::InvalidName) for a name outside the
    /// rule above, [`ReservedName`](DialectErrorKind::ReservedName) for the
    /// name of a built-in dialect.
    pub fn new(name: impl Into<Cow<'static, str>>) -> Result<Self, DialectError> {
        let name = name.into();
        if !valid_name(&name) {
            return Err(DialectError::new(DialectErrorKind::InvalidName));
        }
        if Self::BUILT_IN.contains(&&*name) {
            return Err(DialectError::new(DialectErrorKind::ReservedName));
        }
        Ok(Self::generic_iso().named(name))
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

    /// The revision of the data of the built-in dialect with this name (D-5.3):
    /// the constructors always give the current one. Any change to a built-in
    /// dialect's codes raises its revision and is listed in the changelog.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert_eq!(Dialect::built_in_revision("fanuc-mill"), Some(1));
    /// assert_eq!(Dialect::built_in_revision("shop"), None);
    /// ```
    #[must_use]
    pub fn built_in_revision(name: &str) -> Option<u32> {
        let data = match name {
            "fanuc-mill" => builtin::FANUC_MILL,
            "fanuc-turn" => builtin::FANUC_TURN,
            "haas-mill" => builtin::HAAS_MILL,
            "siemens-iso" => builtin::SIEMENS_ISO,
            "generic-iso" => builtin::GENERIC_ISO,
            _ => return None,
        };
        Some(data.revision)
    }

    /// Fanuc milling controls (0i, 30i and compatibles); axes `X Y Z A B C`.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// assert_eq!(fanuc.axes().collect::<String>(), "XYZABC");
    /// assert_eq!(fanuc.skip_mark(), Some('/'));
    /// ```
    #[must_use]
    pub fn fanuc_mill() -> Self {
        Self::iso(Cow::Borrowed("fanuc-mill"), MILL_AXES, builtin::FANUC_MILL)
    }

    /// Fanuc turning controls; axes `X Y Z B C U W`.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let lathe = Dialect::fanuc_turn();
    /// assert_eq!(lathe.axes().collect::<String>(), "XYZBCUW");
    /// // U and W are the incremental X and Z of a lathe.
    /// assert!(lathe.is_axis('U') && !lathe.is_axis('A'));
    /// ```
    #[must_use]
    pub fn fanuc_turn() -> Self {
        let axes = AsciiSet::letters(b"XYZBCUW");
        let mut lathe = Self::iso(Cow::Borrowed("fanuc-turn"), axes, builtin::FANUC_TURN);
        lathe.tool_change = ToolChange::TWord;
        lathe
    }

    /// Haas mills; axes `X Y Z A B C`.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let haas = Dialect::haas_mill();
    /// assert_eq!(haas.name(), "haas-mill");
    /// assert_eq!(haas.axes().collect::<String>(), "XYZABC");
    /// ```
    #[must_use]
    pub fn haas_mill() -> Self {
        Self::iso(Cow::Borrowed("haas-mill"), MILL_AXES, builtin::HAAS_MILL)
    }

    /// Siemens Sinumerik in ISO mode: `;` comments only; axes `X Y Z A B C`.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let siemens = Dialect::siemens_iso();
    /// assert!(siemens.semicolon_comments());
    /// assert!(!siemens.paren_comments());
    /// ```
    #[must_use]
    pub fn siemens_iso() -> Self {
        Self::iso(
            Cow::Borrowed("siemens-iso"),
            MILL_AXES,
            builtin::SIEMENS_ISO,
        )
        .with_paren_comments(false)
    }

    /// Plain ISO 6983 with the common extensions: `( )` and `;` comments, `/`
    /// block skip, `%` delimiters, `N` block numbers, axes `X Y Z A B C U V W`.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let iso = Dialect::generic_iso();
    /// assert_eq!(iso, Dialect::default());
    /// assert_eq!(iso.axes().collect::<String>(), "XYZABCUVW");
    /// ```
    #[must_use]
    pub fn generic_iso() -> Self {
        let axes = AsciiSet::letters(AXIS_ORDER);
        Self::iso(Cow::Borrowed("generic-iso"), axes, builtin::GENERIC_ISO)
    }

    const fn iso(name: Cow<'static, str>, axes: AsciiSet, data: Builtin) -> Self {
        Self {
            name,
            paren_comments: true,
            semicolon_comments: true,
            skip_mark: Some(b'/'),
            program_delimiters: AsciiSet::EMPTY.with(b'%'),
            block_address: b'N',
            axes,
            codes: Cow::Borrowed(data.codes),
            complete: data.complete,
            tool_change: ToolChange::M6,
            addresses: WordAddresses::ISO,
            absolute_arc_centres: false,
            arc_tolerance: Self::ARC_TOLERANCE,
            radius_tolerance: Self::RADIUS_TOLERANCE,
        }
    }

    /// The dialect's name.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// for name in Dialect::BUILT_IN {
    ///     assert_eq!(Dialect::built_in(name).map(|d| d.name().to_owned()).as_deref(), Some(name));
    /// }
    /// ```
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether `( … )` is a comment.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert!(Dialect::fanuc_mill().paren_comments());
    /// assert!(!Dialect::siemens_iso().paren_comments());
    /// ```
    #[must_use]
    pub const fn paren_comments(&self) -> bool {
        self.paren_comments
    }

    /// Whether `;` starts a comment that runs to the end of the line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert!(Dialect::siemens_iso().semicolon_comments());
    /// assert!(!Dialect::new("shop")?.with_semicolon_comments(false).semicolon_comments());
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    #[must_use]
    pub const fn semicolon_comments(&self) -> bool {
        self.semicolon_comments
    }

    /// The block-skip character, if the dialect has block skip.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert_eq!(Dialect::fanuc_mill().skip_mark(), Some('/'));
    /// assert_eq!(Dialect::new("shop")?.with_skip_mark(None)?.skip_mark(), None);
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    #[must_use]
    pub fn skip_mark(&self) -> Option<char> {
        self.skip_mark.map(char::from)
    }

    /// The characters that delimit a program, in ascending order.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let shop = Dialect::new("shop")?.with_program_delimiters(['%', '$'])?;
    /// assert_eq!(shop.program_delimiters().collect::<String>(), "$%");
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    pub fn program_delimiters(&self) -> impl Iterator<Item = char> + '_ {
        self.program_delimiters.chars()
    }

    /// Whether `c` delimits a program.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// assert!(fanuc.is_program_delimiter('%'));
    /// assert!(!fanuc.is_program_delimiter('$'));
    /// ```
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
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert_eq!(Dialect::fanuc_mill().block_address(), 'N');
    /// assert_eq!(Dialect::new("shop")?.with_block_address('q')?.block_address(), 'Q');
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    #[must_use]
    pub fn block_address(&self) -> char {
        char::from(self.block_address)
    }

    /// The addresses of axis words, in the conventional order `X Y Z A B C U V
    /// W` and then alphabetically.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let shop = Dialect::new("shop")?.with_axes(['E', 'z', 'A', 'x'])?;
    /// // Conventional order first, then the others alphabetically.
    /// assert_eq!(shop.axes().collect::<String>(), "XZAE");
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    pub fn axes(&self) -> impl Iterator<Item = char> + '_ {
        AXIS_ORDER
            .iter()
            .copied()
            .chain((b'A'..=b'Z').filter(|b| !AXIS_ORDER.contains(b)))
            .filter(|&b| self.axes.contains(b))
            .map(char::from)
    }

    /// Whether `address` (in either case) is an axis address.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// assert!(fanuc.is_axis('x') && fanuc.is_axis('C'));
    /// assert!(!fanuc.is_axis('F'));
    /// ```
    #[must_use]
    pub fn is_axis(&self, address: char) -> bool {
        u8::try_from(address).is_ok_and(|b| self.axes.contains(b.to_ascii_uppercase()))
    }

    /// Sets whether `( … )` is a comment.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::{tokens, TokenKind};
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// let no_parens = Dialect::new("shop")?.with_paren_comments(false);
    /// let first = |dialect| tokens("(NOTE) G0", dialect).next().map(|t| t.kind());
    /// assert!(matches!(first(&fanuc), Some(TokenKind::Comment)));
    /// assert!(!matches!(first(&no_parens), Some(TokenKind::Comment)));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    #[must_use]
    pub fn with_paren_comments(mut self, enabled: bool) -> Self {
        self.paren_comments = enabled;
        self
    }

    /// Sets whether `;` starts a comment.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::{tokens, TokenKind};
    ///
    /// let shop = Dialect::new("shop")?.with_semicolon_comments(false);
    /// let comment = tokens("G0 X1 ;rapid", &shop).any(|t| matches!(t.kind(), TokenKind::Comment));
    /// assert!(!comment);
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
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
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectErrorKind};
    ///
    /// let shop = Dialect::new("shop")?.with_skip_mark(Some('!'))?;
    /// assert_eq!(shop.skip_mark(), Some('!'));
    /// let error = Dialect::new("shop")?.with_skip_mark(Some('%')).unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::ConflictingMark('%'));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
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
    /// block-skip character; [`RepeatedItem`](DialectErrorKind::RepeatedItem)
    /// if one is given twice.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectErrorKind};
    ///
    /// let shop = Dialect::new("shop")?.with_program_delimiters(['$'])?;
    /// assert!(shop.is_program_delimiter('$') && !shop.is_program_delimiter('%'));
    /// let error = Dialect::new("shop")?.with_program_delimiters(['(']).unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::InvalidMark('('));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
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
            if set.contains(b) {
                return Err(DialectError::new(DialectErrorKind::RepeatedItem(c)));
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
    /// an ASCII letter; [`ConflictingRole`](DialectErrorKind::ConflictingRole)
    /// if the letter has another role (D-2.1).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let shop = Dialect::new("shop")?.with_block_address('q')?;
    /// let program = Program::new("Q10 G0 X1\nQ20 M30", shop)?;
    /// let blocks: Vec<_> = program.lines().filter_map(|l| l.facts().block_number()).collect();
    /// assert_eq!(blocks, [10, 20]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_block_address(mut self, address: char) -> Result<Self, DialectError> {
        let letter = letter(address)?;
        self.check_role(letter, Role::Block)?;
        self.block_address = letter;
        Ok(self)
    }

    /// Sets the addresses of axis words; they are stored in upper case.
    ///
    /// # Errors
    ///
    /// [`InvalidAxis`](DialectErrorKind::InvalidAxis) unless every address is
    /// an ASCII letter; [`RepeatedItem`](DialectErrorKind::RepeatedItem) if
    /// one is given twice, in either case;
    /// [`ConflictingRole`](DialectErrorKind::ConflictingRole) if its letter has
    /// another role (D-2.1).
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectErrorKind};
    ///
    /// let router = Dialect::new("router")?.with_axes("XYZ".chars())?;
    /// assert!(!router.is_axis('A'));
    /// let error = Dialect::new("shop")?.with_axes(['X', '1']).unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::InvalidAxis('1'));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    pub fn with_axes(mut self, axes: impl IntoIterator<Item = char>) -> Result<Self, DialectError> {
        let mut set = AsciiSet::EMPTY;
        for address in axes {
            let b = match u8::try_from(address) {
                Ok(b) if b.is_ascii_alphabetic() => b.to_ascii_uppercase(),
                _ => return Err(DialectError::new(DialectErrorKind::InvalidAxis(address))),
            };
            if set.contains(b) {
                return Err(DialectError::new(DialectErrorKind::RepeatedItem(
                    char::from(b),
                )));
            }
            self.check_role(b, Role::Axis)?;
            set = set.with(b);
        }
        self.axes = set;
        Ok(self)
    }

    /// The entry of the code `address``code`, if the dialect knows it (D-1.3),
    /// with the address in either case. `G1`, `G01` and `G1.0` are one code;
    /// `G54.1` is another than `G54`.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// assert!(fanuc.code('g', "01".parse()?).is_some());
    /// assert!(fanuc.code('G', "54.1".parse()?).is_none());
    /// # Ok::<(), nclex::number::ParseDecimalError>(())
    /// ```
    #[must_use]
    pub fn code(&self, address: char, code: Decimal) -> Option<&Code> {
        let address = code_address(address)?;
        let i = self.find(address, code).ok()?;
        self.codes.get(i).map(|row| &row.entry)
    }

    /// The effects of the G or M code `address``code` (state specification,
    /// M-1.1), with the address in either case; none for a code the dialect
    /// does not know. Only integer codes up to 65535 have effects.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::{Effect, Spindle};
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// assert!(fanuc.effects('m', 3).contains(Effect::Spindle(Spindle::Clockwise)));
    /// assert!(fanuc.effects('M', 6).is_empty());
    /// ```
    #[must_use]
    pub fn effects(&self, address: char, code: u16) -> Effects {
        let Some(address) = code_address(address) else {
            return Effects::NONE;
        };
        let code = Decimal::from_valid_parts(i64::from(code), 0);
        match self.find(address, code) {
            Ok(i) => self
                .codes
                .get(i)
                .map_or(Effects::NONE, |row| row.entry.effects()),
            Err(_) => Effects::NONE,
        }
    }

    /// The integer codes below `limit` that have effects, as `(address, code,
    /// row)`, for the index of the state walk.
    #[cfg(feature = "sim")]
    pub(crate) fn effect_rows(&self, limit: u16) -> impl Iterator<Item = (u8, u16, usize)> + '_ {
        self.codes.iter().enumerate().filter_map(move |(i, row)| {
            let code = u16::try_from(row.code.to_i64()?).ok()?;
            (code < limit && !row.entry.effects().is_empty()).then_some((row.address, code, i))
        })
    }

    /// The effects of the code in row `row` of the tables.
    #[cfg(feature = "sim")]
    pub(crate) fn effects_at(&self, row: usize) -> Effects {
        self.codes
            .get(row)
            .map_or(Effects::NONE, |row| row.entry.effects())
    }

    /// Every known code, as `(address, code, entry)`, ordered by address and
    /// then value; each code in its shortest form (`G1`, `G54.1`).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::Effect;
    ///
    /// let units: Vec<_> = Dialect::fanuc_mill()
    ///     .codes()
    ///     .filter(|(_, _, entry)| entry.effects().iter().any(|e| matches!(e, Effect::Units(_))))
    ///     .map(|(address, code, _)| format!("{address}{code}"))
    ///     .collect();
    /// assert_eq!(units, ["G20", "G21"]);
    /// ```
    pub fn codes(&self) -> impl Iterator<Item = (char, Decimal, &Code)> + '_ {
        self.codes
            .iter()
            .map(|row| (char::from(row.address), row.code, &row.entry))
    }

    /// Makes `address``code` a known code with this entry, replacing the whole
    /// entry of a code the dialect knows.
    ///
    /// ```
    /// use nclex::dialect::{Code, Dialect};
    /// use nclex::modal::{Effect, Motion};
    ///
    /// let cycle = Code::new().with_effect(Effect::Motion(Motion::Cycle(181)))?;
    /// let shop = Dialect::new("shop")?
    ///     .with_code('G', "181".parse()?, cycle)?
    ///     .with_code('G', "54.1".parse()?, Code::new().with_description("Extra offsets")?)?;
    /// assert!(shop.effects('G', 181).contains(Effect::Motion(Motion::Cycle(181))));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidCodeAddress`](DialectErrorKind::InvalidCodeAddress) unless the
    /// address is `G` or `M`, in either case;
    /// [`InvalidCode`](DialectErrorKind::InvalidCode) for a negative code;
    /// [`EffectOnCode`](DialectErrorKind::EffectOnCode) for effects on a code
    /// with a fraction or above 65535.
    pub fn with_code(
        mut self,
        address: char,
        code: Decimal,
        entry: Code,
    ) -> Result<Self, DialectError> {
        let letter = code_address(address).ok_or(DialectError::new(
            DialectErrorKind::InvalidCodeAddress(address),
        ))?;
        let code = shortest(code);
        if code.mantissa() < 0 {
            return Err(DialectError::new(DialectErrorKind::InvalidCode(
                char::from(letter),
                code,
            )));
        }
        let effect_code = code.to_i64().is_some_and(|c| c <= i64::from(u16::MAX));
        if !entry.effects().is_empty() && !effect_code {
            return Err(DialectError::new(DialectErrorKind::EffectOnCode(
                char::from(letter),
                code,
            )));
        }
        match self.find(letter, code) {
            Ok(i) => {
                if self.codes.get(i).map(|row| &row.entry) != Some(&entry) {
                    if let Some(row) = self.codes.to_mut().get_mut(i) {
                        row.entry = entry;
                    }
                }
            }
            Err(i) => self.codes.to_mut().insert(
                i,
                Row {
                    address: letter,
                    code,
                    entry,
                },
            ),
        }
        Ok(self)
    }

    /// Takes the code `address``code` out of the dialect's tables.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let shop = Dialect::new("shop")?.without_code('G', "53".parse()?)?;
    /// assert!(shop.code('G', "53".parse()?).is_none());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidCodeAddress`](DialectErrorKind::InvalidCodeAddress) unless the
    /// address is `G` or `M`; [`UnknownCode`](DialectErrorKind::UnknownCode)
    /// if the dialect does not know the code;
    /// [`ToolChangeWithoutM6`](DialectErrorKind::ToolChangeWithoutM6) for `M6`
    /// while tools change by `M6` (D-2.2).
    pub fn without_code(mut self, address: char, code: Decimal) -> Result<Self, DialectError> {
        let letter = code_address(address).ok_or(DialectError::new(
            DialectErrorKind::InvalidCodeAddress(address),
        ))?;
        let code = shortest(code);
        let Ok(i) = self.find(letter, code) else {
            return Err(DialectError::new(DialectErrorKind::UnknownCode(
                char::from(letter),
                code,
            )));
        };
        if self.tool_change == ToolChange::M6 && letter == b'M' && code == M6 {
            return Err(DialectError::new(DialectErrorKind::ToolChangeWithoutM6));
        }
        self.codes.to_mut().remove(i);
        Ok(self)
    }

    fn find(&self, address: u8, code: Decimal) -> Result<usize, usize> {
        self.codes
            .binary_search_by(|row| (row.address, row.code).cmp(&(address, code)))
    }

    /// Whether the table of `address` lists every code the control knows
    /// (D-1.3), so that a code it does not list is unknown to the control; a
    /// table that is not complete lists only the codes the dialect needs.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// // The built-in dialects list every code they know.
    /// assert!(Dialect::fanuc_mill().has_complete_table('G'));
    /// let shop = Dialect::new("shop")?.with_complete_table('G', false)?;
    /// assert!(shop.has_complete_table('m') && !shop.has_complete_table('G'));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    #[must_use]
    pub fn has_complete_table(&self, address: char) -> bool {
        code_address(address).is_some_and(|letter| self.complete & table_bit(letter) != 0)
    }

    /// Sets whether the table of `address` is complete.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectErrorKind};
    ///
    /// let error = Dialect::new("shop")?.with_complete_table('T', true).unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::InvalidCodeAddress('T'));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidCodeAddress`](DialectErrorKind::InvalidCodeAddress) unless the
    /// address is `G` or `M`, in either case.
    pub fn with_complete_table(
        mut self,
        address: char,
        complete: bool,
    ) -> Result<Self, DialectError> {
        let letter = code_address(address).ok_or(DialectError::new(
            DialectErrorKind::InvalidCodeAddress(address),
        ))?;
        if complete {
            self.complete |= table_bit(letter);
        } else {
            self.complete &= !table_bit(letter);
        }
        Ok(self)
    }

    /// How the control changes tools (D-1.1).
    ///
    /// ```
    /// use nclex::dialect::{Dialect, ToolChange};
    ///
    /// assert_eq!(Dialect::haas_mill().tool_change(), ToolChange::M6);
    /// ```
    #[must_use]
    pub const fn tool_change(&self) -> ToolChange {
        self.tool_change
    }

    /// Sets how the control changes tools.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, ToolChange};
    ///
    /// let turret = Dialect::new("turret")?.with_tool_change(ToolChange::TWord)?;
    /// assert_eq!(turret.tool_change(), ToolChange::TWord);
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`ToolChangeWithoutM6`](DialectErrorKind::ToolChangeWithoutM6) for a
    /// tool change by `M6` in a dialect that does not know `M6` (D-2.2).
    pub fn with_tool_change(mut self, tool_change: ToolChange) -> Result<Self, DialectError> {
        if tool_change == ToolChange::M6 && self.find(b'M', M6).is_err() {
            return Err(DialectError::new(DialectErrorKind::ToolChangeWithoutM6));
        }
        self.tool_change = tool_change;
        Ok(self)
    }

    /// The address of the words that play `role`, in upper case.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, WordRole};
    ///
    /// assert_eq!(Dialect::fanuc_mill().address(WordRole::RadiusOffset), 'D');
    /// ```
    #[must_use]
    pub fn address(&self, role: WordRole) -> char {
        char::from(*self.addresses.get(role))
    }

    /// Sets the address of the words that play `role`; it is stored in upper
    /// case.
    ///
    /// # Errors
    ///
    /// [`InvalidAddress`](DialectErrorKind::InvalidAddress) unless the address is
    /// an ASCII letter; [`ConflictingRole`](DialectErrorKind::ConflictingRole)
    /// if the letter has another role (D-2.1), so that two roles change letters
    /// through a letter without a role.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectErrorKind, WordRole};
    ///
    /// let shop = Dialect::new("shop")?.with_address(WordRole::Tool, 'q')?;
    /// assert_eq!(shop.address(WordRole::Tool), 'Q');
    /// let error = Dialect::new("shop")?.with_address(WordRole::Feed, '#').unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::InvalidAddress('#'));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    pub fn with_address(mut self, role: WordRole, address: char) -> Result<Self, DialectError> {
        let letter = letter(address)?;
        self.check_role(letter, Role::Word(role))?;
        *self.addresses.get_mut(role) = letter;
        Ok(self)
    }

    /// Checks that `letter` has no role but `role` (D-2.1).
    fn check_role(&self, letter: u8, role: Role) -> Result<(), DialectError> {
        let taken = FIXED_ADDRESSES.contains(&letter)
            || (role != Role::Block && self.block_address == letter)
            || (role != Role::Axis && self.axes.contains(letter))
            || WordRole::ALL
                .into_iter()
                .any(|other| role != Role::Word(other) && *self.addresses.get(other) == letter);
        if taken {
            return Err(DialectError::new(DialectErrorKind::ConflictingRole(
                char::from(letter),
            )));
        }
        Ok(())
    }

    /// Whether arc centres `I J K` are absolute coordinates rather than offsets
    /// from the arc's start point (state specification, M-1.3).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert!(!Dialect::fanuc_mill().absolute_arc_centres());
    /// assert!(Dialect::new("shop")?.with_absolute_arc_centres(true).absolute_arc_centres());
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    #[must_use]
    pub const fn absolute_arc_centres(&self) -> bool {
        self.absolute_arc_centres
    }

    /// Sets whether arc centres `I J K` are absolute coordinates.
    ///
    /// With the `sim` feature, for path lengths:
    ///
    /// ```
    /// # #[cfg(feature = "sim")] {
    /// use nclex::dialect::Dialect;
    /// use nclex::path::path_lengths;
    /// use nclex::program::Program;
    ///
    /// // I0 J5 as an offset from X10 Y0 puts the centre at X10 Y5, a half circle
    /// // of radius 5; as coordinates, at X0 Y5, a shorter arc of radius 11.18.
    /// let source = "G0 X10 Y0\nG3 X10 Y10 I0 J5 F100\n";
    /// let absolute = Dialect::new("shop")?.with_absolute_arc_centres(true);
    /// let offsets = Program::new(source, Dialect::new("shop")?)?;
    /// let centres = Program::new(source, absolute)?;
    /// assert_eq!(path_lengths(&offsets, 3).arc().to_string(), "15.708");
    /// assert_eq!(path_lengths(&centres, 3).arc().to_string(), "10.367");
    /// # }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn with_absolute_arc_centres(mut self, absolute: bool) -> Self {
        self.absolute_arc_centres = absolute;
        self
    }

    /// The arc tolerance of the built-in dialects: 0.002, which covers end
    /// points rounded to 3 decimals.
    pub const ARC_TOLERANCE: Decimal = Decimal::from_valid_parts(2, 3);

    /// How far the half chord of an arc given by `R` may exceed `|R|`, in
    /// program units (state specification, M-1.5). Within it the arc is
    /// measured as a half circle; 0 accepts no excess, as nctab.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert_eq!(Dialect::fanuc_mill().arc_tolerance().to_string(), "0.002");
    /// let exact = Dialect::fanuc_mill().with_arc_tolerance("0".parse()?)?;
    /// assert_eq!(exact.arc_tolerance().to_string(), "0");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn arc_tolerance(&self) -> Decimal {
        self.arc_tolerance
    }

    /// Sets the arc tolerance (M-1.5).
    ///
    /// # Errors
    ///
    /// [`InvalidArcTolerance`](DialectErrorKind::InvalidArcTolerance) if it is
    /// negative.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectErrorKind};
    ///
    /// let loose = Dialect::new("shop")?.with_arc_tolerance("0.01".parse()?)?;
    /// assert_eq!(loose.arc_tolerance().to_string(), "0.01");
    /// let error = Dialect::new("shop")?.with_arc_tolerance("-1".parse()?).unwrap_err();
    /// assert!(matches!(error.kind(), DialectErrorKind::InvalidArcTolerance(_)));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_arc_tolerance(mut self, tolerance: Decimal) -> Result<Self, DialectError> {
        if tolerance.mantissa() < 0 {
            return Err(DialectError::new(DialectErrorKind::InvalidArcTolerance(
                tolerance,
            )));
        }
        self.arc_tolerance = tolerance;
        Ok(self)
    }

    /// The radius tolerance of the built-in dialects: 0.001.
    pub const RADIUS_TOLERANCE: Decimal = Decimal::from_valid_parts(1, 3);

    /// How far the radius of an `I J K` arc at its end may differ from its
    /// radius at the start, in program units (lint specification, N-1.4).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert_eq!(Dialect::fanuc_mill().radius_tolerance().to_string(), "0.001");
    /// ```
    #[must_use]
    pub const fn radius_tolerance(&self) -> Decimal {
        self.radius_tolerance
    }

    /// Sets the radius tolerance (N-1.4).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let loose = Dialect::new("shop")?.with_radius_tolerance("0.01".parse()?)?;
    /// assert_eq!(loose.radius_tolerance().to_string(), "0.01");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidRadiusTolerance`](DialectErrorKind::InvalidRadiusTolerance) if
    /// it is negative.
    pub fn with_radius_tolerance(mut self, tolerance: Decimal) -> Result<Self, DialectError> {
        if tolerance.mantissa() < 0 {
            return Err(DialectError::new(DialectErrorKind::InvalidRadiusTolerance(
                tolerance,
            )));
        }
        self.radius_tolerance = tolerance;
        Ok(self)
    }
}

/// What a letter is used for, for the consistency check of D-2.1.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Block,
    Axis,
    Word(WordRole),
}

/// The addresses whose meaning the specifications fix (D-2.1).
const FIXED_ADDRESSES: [u8; 7] = *b"GMOIJKR";

/// The code `M6`.
const M6: Decimal = Decimal::from_valid_parts(6, 0);

/// The bit of `G` or `M` in [`Dialect::complete`].
const fn table_bit(letter: u8) -> u8 {
    if letter == b'G' { 1 } else { 2 }
}

/// A code in its shortest form: no trailing zero in the fraction.
fn shortest(code: Decimal) -> Decimal {
    let (mut mantissa, mut scale) = (code.mantissa(), code.scale());
    while scale > 0 && mantissa % 10 == 0 {
        mantissa /= 10;
        scale -= 1;
    }
    Decimal::from_valid_parts(mantissa, scale)
}

/// Whether `name` is a dialect name (D-1.2).
fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=64).contains(&bytes.len())
        && bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Default for Dialect {
    /// [`Dialect::generic_iso`].
    fn default() -> Self {
        Self::generic_iso()
    }
}

/// The role of a word whose address a dialect names (state specification,
/// M-1.2).
///
/// ```
/// use nclex::dialect::{Dialect, WordRole};
///
/// let fanuc = Dialect::fanuc_mill();
/// assert_eq!(WordRole::ALL.map(|role| fanuc.address(role)), ['T', 'D', 'H', 'F', 'S']);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WordRole {
    /// The tool number (`T`).
    Tool,
    /// The cutter radius offset number (`D`).
    RadiusOffset,
    /// The tool length offset number (`H`).
    LengthOffset,
    /// The feed rate (`F`).
    Feed,
    /// The spindle speed (`S`).
    Speed,
}

impl WordRole {
    /// Every role, in the order of the declaration.
    pub const ALL: [Self; 5] = [
        Self::Tool,
        Self::RadiusOffset,
        Self::LengthOffset,
        Self::Feed,
        Self::Speed,
    ];
}

/// The address of each [`WordRole`], in upper case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct WordAddresses {
    tool: u8,
    radius_offset: u8,
    length_offset: u8,
    feed: u8,
    speed: u8,
}

impl WordAddresses {
    const ISO: Self = Self {
        tool: b'T',
        radius_offset: b'D',
        length_offset: b'H',
        feed: b'F',
        speed: b'S',
    };

    const fn get(&self, role: WordRole) -> &u8 {
        match role {
            WordRole::Tool => &self.tool,
            WordRole::RadiusOffset => &self.radius_offset,
            WordRole::LengthOffset => &self.length_offset,
            WordRole::Feed => &self.feed,
            WordRole::Speed => &self.speed,
        }
    }

    const fn get_mut(&mut self, role: WordRole) -> &mut u8 {
        match role {
            WordRole::Tool => &mut self.tool,
            WordRole::RadiusOffset => &mut self.radius_offset,
            WordRole::LengthOffset => &mut self.length_offset,
            WordRole::Feed => &mut self.feed,
            WordRole::Speed => &mut self.speed,
        }
    }
}

/// The data of a built-in dialect that its constructor does not set: its
/// revision and code tables (D-5), generated from its data file.
#[derive(Clone, Copy)]
struct Builtin {
    revision: u32,
    complete: u8,
    codes: &'static [Row],
}

/// A row of a built-in code table.
const fn row(
    address: u8,
    mantissa: i64,
    scale: u8,
    effects: &[Effect],
    description: Option<&'static str>,
) -> Row {
    Row {
        address,
        code: Decimal::from_valid_parts(mantissa, scale),
        entry: Code::of(Effects::of(effects), description),
    }
}

/// `G` or `M` in upper case, for an address in either case.
fn code_address(address: char) -> Option<u8> {
    match address {
        'G' | 'g' => Some(b'G'),
        'M' | 'm' => Some(b'M'),
        _ => None,
    }
}

/// An ASCII letter, in upper case.
fn letter(address: char) -> Result<u8, DialectError> {
    match u8::try_from(address) {
        Ok(b) if b.is_ascii_alphabetic() => Ok(b.to_ascii_uppercase()),
        _ => Err(DialectError::new(DialectErrorKind::InvalidAddress(address))),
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

    /// The bytes of the set in ascending order, as characters; each step
    /// finds the next byte from the bits, without testing the bytes between.
    fn chars(self) -> impl Iterator<Item = char> {
        let mut rest = self.0;
        core::iter::from_fn(move || {
            let b = u8::try_from(rest.trailing_zeros())
                .ok()
                .filter(|&b| b < 128)?;
            rest &= rest - 1;
            Some(char::from(b))
        })
    }
}

/// Why a dialect value was rejected.
///
/// ```
/// use nclex::dialect::Dialect;
///
/// let error = Dialect::new("shop")?.with_block_address('1').unwrap_err();
/// assert_eq!(error.to_string(), "'1' cannot be an address; addresses are ASCII letters");
/// # Ok::<(), nclex::dialect::DialectError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectError {
    kind: DialectErrorKind,
}

impl DialectError {
    const fn new(kind: DialectErrorKind) -> Self {
        Self { kind }
    }

    /// What was wrong.
    ///
    /// ```
    /// use nclex::dialect::{Code, Dialect, DialectErrorKind};
    ///
    /// let error = Dialect::new("shop")?
    ///     .with_code('T', "1".parse()?, Code::new())
    ///     .unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::InvalidCodeAddress('T'));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn kind(&self) -> DialectErrorKind {
        self.kind
    }
}

/// The kind of a [`DialectError`].
///
/// ```
/// use nclex::dialect::{Dialect, DialectErrorKind};
///
/// let error = Dialect::new("shop")?.with_skip_mark(Some('#')).unwrap_err();
/// // `#` starts a macro variable.
/// assert_eq!(error.kind(), DialectErrorKind::InvalidMark('#'));
/// # Ok::<(), nclex::dialect::DialectError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DialectErrorKind {
    /// The character cannot be a skip mark or program delimiter.
    InvalidMark(char),
    /// The character is used both as the skip mark and as a program delimiter.
    ConflictingMark(char),
    /// The character cannot be an address: addresses are ASCII letters.
    InvalidAddress(char),
    /// The character cannot be an axis address.
    InvalidAxis(char),
    /// Only `G` and `M` codes have effects.
    InvalidCodeAddress(char),
    /// An arc tolerance is at least 0.
    InvalidArcTolerance(Decimal),
    /// A dialect name is 1 to 64 characters from `a–z`, `0–9` and `-`,
    /// starting with a letter.
    InvalidName,
    /// The name is that of a built-in dialect.
    ReservedName,
    /// The letter already has another role in the dialect (D-2.1).
    ConflictingRole(char),
    /// The character is given twice in one list.
    RepeatedItem(char),
    /// A code is not negative.
    InvalidCode(char, Decimal),
    /// The dialect does not know the code.
    UnknownCode(char, Decimal),
    /// Only an integer code from 0 to 65535 has effects.
    EffectOnCode(char, Decimal),
    /// A code has at most one effect of each group: these two are of one.
    ConflictingEffects(Effect, Effect),
    /// The code has this effect already.
    RepeatedEffect(Effect),
    /// A description is one line of 1 to 80 characters without control
    /// characters.
    InvalidDescription,
    /// Tools change by `M6`, so the dialect knows `M6` (D-2.2).
    ToolChangeWithoutM6,
    /// A radius tolerance is at least 0.
    InvalidRadiusTolerance(Decimal),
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
                write!(f, "{c:?} cannot be an address; addresses are ASCII letters")
            }
            DialectErrorKind::InvalidAxis(c) => write!(f, "{c:?} cannot be an axis address"),
            DialectErrorKind::InvalidCodeAddress(c) => {
                write!(f, "{c:?} codes have no effects; only G and M codes do")
            }
            DialectErrorKind::InvalidArcTolerance(t) => {
                write!(f, "{t} cannot be an arc tolerance; it must be at least 0")
            }
            DialectErrorKind::InvalidName => f.write_str(
                "a dialect name is 1 to 64 characters from a-z, 0-9 and '-', starting with a letter",
            ),
            DialectErrorKind::ReservedName => {
                f.write_str("the name is that of a built-in dialect; choose another")
            }
            DialectErrorKind::ConflictingRole(c) => write!(
                f,
                "{c:?} already has another role in the dialect; move that role to a free letter first"
            ),
            DialectErrorKind::RepeatedItem(c) => write!(f, "{c:?} is given twice"),
            DialectErrorKind::InvalidCode(a, c) => write!(f, "{a}{c} cannot be a code: codes are not negative"),
            DialectErrorKind::UnknownCode(a, c) => write!(f, "the dialect does not know {a}{c}"),
            DialectErrorKind::EffectOnCode(a, c) => write!(
                f,
                "{a}{c} cannot have effects: only integer codes from 0 to 65535 do"
            ),
            DialectErrorKind::ConflictingEffects(a, b) => write!(
                f,
                "{a:?} and {b:?} are effects of one group; a code has at most one of each"
            ),
            DialectErrorKind::RepeatedEffect(e) => write!(f, "{e:?} is given twice"),
            DialectErrorKind::InvalidDescription => f.write_str(
                "a description is one line of 1 to 80 characters without control characters",
            ),
            DialectErrorKind::ToolChangeWithoutM6 => {
                f.write_str("tools change by M6, so the dialect must know the code M6")
            }
            DialectErrorKind::InvalidRadiusTolerance(t) => {
                write!(f, "{t} cannot be a radius tolerance; it must be at least 0")
            }
        }
    }
}

impl core::error::Error for DialectError {}
