//! Controller dialects: the syntax differences between NC controls, as data.
//!
//! A [`Dialect`] tells the lexer which comment forms exist, which character marks
//! block skip, which characters delimit a program and which address numbers
//! blocks, and tells the line facts which addresses are axes. Five dialects are
//! built in; others are built from [`Dialect::new`] or, with the `serde`
//! feature, loaded from TOML.

use alloc::borrow::Cow;
use core::fmt;

use crate::modal::{Compensation, Distance, Effect, FeedMode, Motion, Plane, Spindle, Units};
use crate::number::Decimal;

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
/// this crate does not use are ignored. A file with the key `format` is
/// refused: it is a dialect file of format 2, which nclex 0.4 and later read.
///
/// Coming in 0.4 ([dialect specification]): files of format 2, which state
/// every field or name a built-in dialect by revision, and refuse anything
/// ambiguous. Files of this form, without `format`, keep loading until 1.0,
/// except that a key this crate does not know is refused, as nctab refuses
/// it; reading one and writing it back converts it to format 2.
///
/// [dialect specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/dialect.md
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
    /// `(address, code, effect)`, sorted by address and code; addresses are
    /// `G` and `M`.
    effects: Cow<'static, [(u8, u16, Effect)]>,
    addresses: WordAddresses,
    absolute_arc_centres: bool,
    arc_tolerance: Decimal,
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
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// let shop = Dialect::new("shop").with_semicolon_comments(false);
    /// assert_eq!(shop.name(), "shop");
    /// // Everything else as in generic-iso.
    /// assert_eq!(shop.axes().collect::<String>(), "XYZABCUVW");
    /// assert!(shop.paren_comments() && !shop.semicolon_comments());
    /// ```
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
        Self::iso(Cow::Borrowed("fanuc-mill"), MILL_AXES)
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
        Self::iso(Cow::Borrowed("fanuc-turn"), AsciiSet::letters(b"XYZBCUW"))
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
        Self::iso(Cow::Borrowed("haas-mill"), MILL_AXES)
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
        Self::iso(Cow::Borrowed("siemens-iso"), MILL_AXES).with_paren_comments(false)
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
            effects: Cow::Borrowed(ISO_EFFECTS),
            addresses: WordAddresses::ISO,
            absolute_arc_centres: false,
            arc_tolerance: Self::ARC_TOLERANCE,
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
    /// assert!(!Dialect::new("shop").with_semicolon_comments(false).semicolon_comments());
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
    /// assert_eq!(Dialect::new("shop").with_skip_mark(None)?.skip_mark(), None);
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
    /// let shop = Dialect::new("shop").with_program_delimiters(['%', '$'])?;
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
    /// assert_eq!(Dialect::new("shop").with_block_address('b')?.block_address(), 'B');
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
    /// let shop = Dialect::new("shop").with_axes(['E', 'z', 'A', 'x'])?;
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
    /// let no_parens = Dialect::new("shop").with_paren_comments(false);
    /// let first = |dialect| tokens("(NOTE) G0", dialect).next().map(|t| t.kind());
    /// assert!(matches!(first(&fanuc), Some(TokenKind::Comment)));
    /// assert!(!matches!(first(&no_parens), Some(TokenKind::Comment)));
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
    /// let shop = Dialect::new("shop").with_semicolon_comments(false);
    /// let comment = tokens("G0 X1 ;rapid", &shop).any(|t| matches!(t.kind(), TokenKind::Comment));
    /// assert!(!comment);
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
    /// let shop = Dialect::new("shop").with_skip_mark(Some('!'))?;
    /// assert_eq!(shop.skip_mark(), Some('!'));
    /// let error = Dialect::new("shop").with_skip_mark(Some('%')).unwrap_err();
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
    /// block-skip character.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectErrorKind};
    ///
    /// let shop = Dialect::new("shop").with_program_delimiters(['$'])?;
    /// assert!(shop.is_program_delimiter('$') && !shop.is_program_delimiter('%'));
    /// let error = Dialect::new("shop").with_program_delimiters(['(']).unwrap_err();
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
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let shop = Dialect::new("shop").with_block_address('b')?;
    /// let program = Program::new("B10 G0 X1\nB20 M30", shop)?;
    /// let blocks: Vec<_> = program.lines().filter_map(|l| l.facts().block_number()).collect();
    /// assert_eq!(blocks, [10, 20]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_block_address(mut self, address: char) -> Result<Self, DialectError> {
        self.block_address = letter(address)?;
        Ok(self)
    }

    /// Sets the addresses of axis words; they are stored in upper case.
    ///
    /// # Errors
    ///
    /// [`InvalidAxis`](DialectErrorKind::InvalidAxis) unless every address is
    /// an ASCII letter.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectErrorKind};
    ///
    /// let router = Dialect::new("router").with_axes("XYZ".chars())?;
    /// assert!(!router.is_axis('A'));
    /// let error = Dialect::new("shop").with_axes(['X', '1']).unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::InvalidAxis('1'));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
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

    /// The effect of the G or M code `address``code` (state specification,
    /// M-1.1), with the address in either case.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::{Effect, Spindle};
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// assert_eq!(fanuc.effect('m', 3), Some(Effect::Spindle(Spindle::Clockwise)));
    /// assert_eq!(fanuc.effect('M', 6), None);
    /// ```
    #[must_use]
    pub fn effect(&self, address: char, code: u16) -> Option<Effect> {
        let address = code_address(address)?;
        let i = self.find_effect(address, code).ok()?;
        self.effects.get(i).map(|&(_, _, effect)| effect)
    }

    /// Every code that has an effect, as `(address, code, effect)`, ordered by
    /// address and then code.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::Effect;
    ///
    /// let units: Vec<_> = Dialect::fanuc_mill()
    ///     .effects()
    ///     .filter(|(_, _, effect)| matches!(effect, Effect::Units(_)))
    ///     .map(|(address, code, _)| format!("{address}{code}"))
    ///     .collect();
    /// assert_eq!(units, ["G20", "G21"]);
    /// ```
    pub fn effects(&self) -> impl Iterator<Item = (char, u16, Effect)> + '_ {
        self.effects
            .iter()
            .map(|&(address, code, effect)| (char::from(address), code, effect))
    }

    /// Gives the G or M code `address``code` an effect, or with `None` takes its
    /// effect away.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::modal::{Effect, Motion};
    ///
    /// let shop = Dialect::new("shop")
    ///     .with_effect('G', 181, Some(Effect::Motion(Motion::Cycle(181))))?
    ///     .with_effect('G', 53, None)?;
    /// assert_eq!(shop.effect('G', 181), Some(Effect::Motion(Motion::Cycle(181))));
    /// assert_eq!(shop.effect('G', 53), None);
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidCodeAddress`](DialectErrorKind::InvalidCodeAddress) unless the
    /// address is `G` or `M`, in either case.
    pub fn with_effect(
        mut self,
        address: char,
        code: u16,
        effect: Option<Effect>,
    ) -> Result<Self, DialectError> {
        let Some(letter) = code_address(address) else {
            return Err(DialectError::new(DialectErrorKind::InvalidCodeAddress(
                address,
            )));
        };
        match (self.find_effect(letter, code), effect) {
            (Ok(i), Some(effect)) => {
                if self.effects.get(i).map(|e| e.2) != Some(effect) {
                    if let Some(entry) = self.effects.to_mut().get_mut(i) {
                        entry.2 = effect;
                    }
                }
            }
            (Ok(i), None) => {
                self.effects.to_mut().remove(i);
            }
            (Err(i), Some(effect)) => self.effects.to_mut().insert(i, (letter, code, effect)),
            (Err(_), None) => {}
        }
        Ok(self)
    }

    /// Takes away every effect for which `remove` is true.
    #[cfg(feature = "serde")]
    pub(crate) fn without_effects(mut self, remove: impl Fn(Effect) -> bool) -> Self {
        if self.effects.iter().any(|e| remove(e.2)) {
            self.effects.to_mut().retain(|e| !remove(e.2));
        }
        self
    }

    fn find_effect(&self, address: u8, code: u16) -> Result<usize, usize> {
        self.effects
            .binary_search_by_key(&(address, code), |&(a, c, _)| (a, c))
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
    /// an ASCII letter.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectErrorKind, WordRole};
    ///
    /// let shop = Dialect::new("shop").with_address(WordRole::Tool, 'q')?;
    /// assert_eq!(shop.address(WordRole::Tool), 'Q');
    /// let error = Dialect::new("shop").with_address(WordRole::Feed, '#').unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::InvalidAddress('#'));
    /// # Ok::<(), nclex::dialect::DialectError>(())
    /// ```
    pub fn with_address(mut self, role: WordRole, address: char) -> Result<Self, DialectError> {
        *self.addresses.get_mut(role) = letter(address)?;
        Ok(self)
    }

    /// Whether arc centres `I J K` are absolute coordinates rather than offsets
    /// from the arc's start point (state specification, M-1.3).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    ///
    /// assert!(!Dialect::fanuc_mill().absolute_arc_centres());
    /// assert!(Dialect::new("shop").with_absolute_arc_centres(true).absolute_arc_centres());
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
    /// let absolute = Dialect::new("shop").with_absolute_arc_centres(true);
    /// let offsets = Program::new(source, Dialect::new("shop"))?;
    /// let centres = Program::new(source, absolute)?;
    /// assert_eq!(path_lengths(&offsets, 3).arc().to_string(), "15.708");
    /// assert_eq!(path_lengths(&centres, 3).arc().to_string(), "10.367");
    /// # }
    /// # Ok::<(), nclex::program::ProgramError>(())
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
    /// let loose = Dialect::new("shop").with_arc_tolerance("0.01".parse()?)?;
    /// assert_eq!(loose.arc_tolerance().to_string(), "0.01");
    /// let error = Dialect::new("shop").with_arc_tolerance("-1".parse()?).unwrap_err();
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

/// The code effects of the built-in dialects (state specification, M-1.1),
/// sorted by address and code.
const ISO_EFFECTS: &[(u8, u16, Effect)] = {
    use Effect as E;
    &[
        (b'G', 0, E::Motion(Motion::Rapid)),
        (b'G', 1, E::Motion(Motion::Linear)),
        (b'G', 2, E::Motion(Motion::ArcClockwise)),
        (b'G', 3, E::Motion(Motion::ArcCounterClockwise)),
        (b'G', 17, E::Plane(Plane::XY)),
        (b'G', 18, E::Plane(Plane::ZX)),
        (b'G', 19, E::Plane(Plane::YZ)),
        (b'G', 20, E::Units(Units::Inch)),
        (b'G', 21, E::Units(Units::Millimetre)),
        (b'G', 28, E::ReferenceReturn),
        (b'G', 30, E::ReferenceReturn),
        (b'G', 40, E::Compensation(Compensation::Off)),
        (b'G', 41, E::Compensation(Compensation::Left)),
        (b'G', 42, E::Compensation(Compensation::Right)),
        (b'G', 53, E::ReferenceReturn),
        (b'G', 73, E::Motion(Motion::Cycle(73))),
        (b'G', 74, E::Motion(Motion::Cycle(74))),
        (b'G', 76, E::Motion(Motion::Cycle(76))),
        (b'G', 80, E::CancelCycle),
        (b'G', 81, E::Motion(Motion::Cycle(81))),
        (b'G', 82, E::Motion(Motion::Cycle(82))),
        (b'G', 83, E::Motion(Motion::Cycle(83))),
        (b'G', 84, E::Motion(Motion::Cycle(84))),
        (b'G', 85, E::Motion(Motion::Cycle(85))),
        (b'G', 86, E::Motion(Motion::Cycle(86))),
        (b'G', 87, E::Motion(Motion::Cycle(87))),
        (b'G', 88, E::Motion(Motion::Cycle(88))),
        (b'G', 89, E::Motion(Motion::Cycle(89))),
        (b'G', 90, E::Distance(Distance::Absolute)),
        (b'G', 91, E::Distance(Distance::Incremental)),
        (b'G', 94, E::FeedMode(FeedMode::PerMinute)),
        (b'G', 95, E::FeedMode(FeedMode::PerRevolution)),
        (b'M', 2, E::Spindle(Spindle::Stopped)),
        (b'M', 3, E::Spindle(Spindle::Clockwise)),
        (b'M', 4, E::Spindle(Spindle::CounterClockwise)),
        (b'M', 5, E::Spindle(Spindle::Stopped)),
        (b'M', 7, E::Coolant(true)),
        (b'M', 8, E::Coolant(true)),
        (b'M', 9, E::Coolant(false)),
        (b'M', 19, E::Spindle(Spindle::Stopped)),
        (b'M', 30, E::Spindle(Spindle::Stopped)),
    ]
};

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

    fn chars(self) -> impl Iterator<Item = char> {
        (0..128_u8)
            .filter(move |&b| self.contains(b))
            .map(char::from)
    }
}

/// Why a dialect value was rejected.
///
/// ```
/// use nclex::dialect::Dialect;
///
/// let error = Dialect::new("shop").with_block_address('1').unwrap_err();
/// assert_eq!(error.to_string(), "'1' cannot be an address; addresses are ASCII letters");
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
    /// use nclex::dialect::{Dialect, DialectErrorKind};
    ///
    /// let error = Dialect::new("shop").with_effect('T', 1, None).unwrap_err();
    /// assert_eq!(error.kind(), DialectErrorKind::InvalidCodeAddress('T'));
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
/// let error = Dialect::new("shop").with_skip_mark(Some('#')).unwrap_err();
/// // `#` starts a macro variable.
/// assert_eq!(error.kind(), DialectErrorKind::InvalidMark('#'));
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
        }
    }
}

impl core::error::Error for DialectError {}
