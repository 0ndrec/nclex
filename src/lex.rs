//! Tokens of one line, and the facts they establish about it.
//!
//! [`tokens`] splits a line's content into [`Token`]s as the
//! [lexical specification] defines. It never fails and never allocates: every
//! character belongs to exactly one token, tokens borrow the line, and problems
//! are reported as [`Diagnostic`]s on the tokens they concern.
//!
//! [`facts`] tells what the line is ([`LineKind`]), its block number and its
//! block skip, without allocating either.
//!
//! [lexical specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/lexical.md

use core::fmt;
use core::iter::FusedIterator;
use core::ops::Range;
use core::str::FromStr;

use crate::dialect::Dialect;
use crate::number::Decimal;

mod facts;

pub(crate) use facts::line_kind;
pub use facts::{BlockSkip, LineFacts, LineKind};

/// Splits one line's content (without its terminator) into tokens.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::{tokens, TokenKind, Value};
///
/// let dialect = Dialect::fanuc_mill();
/// let mut line = tokens("G01 X-1.5 (cut)", &dialect);
///
/// let g = line.next().unwrap();
/// assert_eq!(g.text(), "G01");
/// let TokenKind::Word { address, value: Value::Number(n) } = g.kind() else { panic!() };
/// assert_eq!((address, n.to_string().as_str()), ('G', "1"));
///
/// let kinds: Vec<_> = line.map(|t| t.kind()).collect();
/// assert!(matches!(kinds[..], [
///     TokenKind::Space, TokenKind::Word { address: 'X', .. }, TokenKind::Space, TokenKind::Comment
/// ]));
/// ```
#[must_use]
pub fn tokens<'a>(line: &'a str, dialect: &'a Dialect) -> Tokens<'a> {
    Tokens {
        line,
        dialect,
        position: 0,
        has_content: false,
    }
}

/// The facts of one line's content (without its terminator): kind, block
/// number and block skip.
///
/// The same as [`LineFacts::of`] the line's [`tokens`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::{facts, LineKind};
///
/// let fanuc = Dialect::fanuc_mill();
/// assert_eq!(facts("N10 G90 G54", &fanuc).kind(), LineKind::Prep);
/// assert_eq!(facts("N10 G90 G54", &fanuc).block_number(), Some(10));
/// assert_eq!(facts("(ROUGHING)", &fanuc).kind(), LineKind::Comment);
/// assert!(facts("/M01", &fanuc).is_skipped());
/// ```
#[must_use]
pub fn facts(line: &str, dialect: &Dialect) -> LineFacts {
    LineFacts::of(tokens(line, dialect), dialect)
}

/// An iterator over the tokens of a line.
///
/// Created by [`tokens`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::tokens;
///
/// let fanuc = Dialect::fanuc_mill();
/// let line = "N10 G0 X1";
/// let joined: String = tokens(line, &fanuc).map(|t| t.text()).collect();
/// assert_eq!(joined, line);
/// ```
#[derive(Debug, Clone)]
pub struct Tokens<'a> {
    line: &'a str,
    dialect: &'a Dialect,
    position: usize,
    has_content: bool,
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        let bytes = self.line.as_bytes();
        let start = self.position;
        let &first = bytes.get(start)?;
        let (end, kind, diagnostic) = self.token_at(bytes, start, first);
        if !matches!(kind, TokenKind::Space | TokenKind::Skip) {
            self.has_content = true;
        }
        self.position = end;
        Some(Token {
            kind,
            text: slice(self.line, start, end),
            start,
            diagnostic,
        })
    }
}

/// The end, kind and diagnostic of the token starting at some position.
type Scanned<'a> = (usize, TokenKind<'a>, Option<DiagnosticCode>);

impl<'a> Tokens<'a> {
    /// The token that starts with `first` at `start`; the first matching rule
    /// of section 4 wins.
    fn token_at(&self, bytes: &[u8], start: usize, first: u8) -> Scanned<'a> {
        let dialect = self.dialect;
        if is_space(first) {
            // L-4.1
            (skip_spaces(bytes, start), TokenKind::Space, None)
        } else if first == b';' && dialect.semicolon_comments() {
            // L-4.2
            (bytes.len(), TokenKind::Comment, None)
        } else if first == b'(' && dialect.paren_comments() {
            // L-4.3
            match find(bytes, start + 1, b')') {
                Some(close) => (close + 1, TokenKind::Comment, None),
                None => (
                    bytes.len(),
                    TokenKind::Comment,
                    Some(DiagnosticCode::UnclosedComment),
                ),
            }
        } else if Some(first) == dialect.skip_byte() && !self.has_content {
            // L-4.4
            let level = usize::from(bytes.get(start + 1).is_some_and(u8::is_ascii_digit));
            (start + 1 + level, TokenKind::Skip, None)
        } else if dialect.is_delimiter_byte(first) {
            // L-4.5
            (start + 1, TokenKind::Delimiter, None)
        } else if first == b'#' {
            // L-4.6
            match self.variable_end(bytes, start) {
                None => (start + 1, TokenKind::Other, Some(DiagnosticCode::BadMacro)),
                Some(variable) => {
                    let end = self.assignment_end(bytes, variable).unwrap_or(variable);
                    (end, TokenKind::Macro, None)
                }
            }
        } else if first.is_ascii_alphabetic() {
            self.letter(bytes, start, first)
        } else if let Some(end) =
            bracketed_name_end(bytes, start).and_then(|name| self.assignment_end(bytes, name))
        {
            // L-4.6: `[#name]=…`
            (end, TokenKind::Macro, None)
        } else {
            // L-4.11: one character, however many bytes it takes.
            let width = self
                .line
                .get(start..)
                .and_then(|rest| rest.chars().next())
                .map_or(1, char::len_utf8);
            (
                start + width,
                TokenKind::Other,
                Some(DiagnosticCode::UnexpectedChar),
            )
        }
    }

    /// Rules L-4.7 to L-4.10, for a token starting with a letter.
    fn letter(&self, bytes: &[u8], start: usize, first: u8) -> Scanned<'a> {
        let after = start + 1;
        let number = scan_number(bytes, after);
        if number.is_none() {
            if let Some(keyword) = keyword_end(bytes, start) {
                return (self.statement_end(bytes, keyword), TokenKind::Macro, None);
            }
        }
        let address = char::from(first.to_ascii_uppercase());
        if let Some(Number { start, end, value }) = number {
            let (value, diagnostic) = match value {
                Some(number) => (Value::Number(number), None),
                None => (
                    Value::OutOfRange(slice(self.line, start, end)),
                    Some(DiagnosticCode::NumberOutOfRange),
                ),
            };
            return (end, TokenKind::Word { address, value }, diagnostic);
        }
        let unsigned = after + usize::from(matches!(bytes.get(after), Some(b'+' | b'-')));
        let expression_end = match bytes.get(unsigned) {
            Some(b'#') => self.variable_end(bytes, unsigned),
            Some(b'[') => Some(brackets_end(bytes, unsigned)),
            _ => None,
        };
        if let Some(end) = expression_end {
            let value = Value::Expression(slice(self.line, after, end));
            return (end, TokenKind::Word { address, value }, None);
        }
        let letters = bytes.get(after..).map_or(0, |rest| {
            rest.iter().take_while(|b| b.is_ascii_alphabetic()).count()
        });
        (
            after + letters,
            TokenKind::Other,
            Some(DiagnosticCode::WordNoValue),
        )
    }

    /// The end of a macro variable whose `#` is at `hash` (L-4.6): `#digits`,
    /// `#[…]`, or `#` and a name the dialect gives, with the bracketed group
    /// that directly follows it.
    fn variable_end(&self, bytes: &[u8], hash: usize) -> Option<usize> {
        let from = hash + 1;
        let rest = bytes.get(from..)?;
        match rest.first()? {
            b'[' => Some(brackets_end(bytes, from)),
            b if b.is_ascii_digit() => Some(digits_end(bytes, from)),
            _ => {
                let end = from + self.dialect.variable_name_len(rest)?;
                Some(if bytes.get(end) == Some(&b'[') {
                    brackets_end(bytes, end)
                } else {
                    end
                })
            }
        }
    }

    /// The end of the assignment to the variable that ends at `variable`, if
    /// `=` follows it (L-4.6).
    fn assignment_end(&self, bytes: &[u8], variable: usize) -> Option<usize> {
        let equals = skip_spaces(bytes, variable);
        (bytes.get(equals) == Some(&b'=')).then(|| self.statement_end(bytes, equals + 1))
    }

    /// The end of a macro statement's right-hand side starting at `from`: the
    /// start of a comment or the end of the line, skipping bracketed groups,
    /// without trailing whitespace.
    fn statement_end(&self, bytes: &[u8], from: usize) -> usize {
        let dialect = self.dialect;
        let mut at = from;
        while let Some(&b) = bytes.get(at) {
            if (b == b';' && dialect.semicolon_comments())
                || (b == b'(' && dialect.paren_comments())
            {
                break;
            }
            at = if b == b'[' {
                brackets_end(bytes, at)
            } else {
                at + 1
            };
        }
        while at > from && bytes.get(at - 1).is_some_and(|&b| is_space(b)) {
            at -= 1;
        }
        at
    }
}

/// `line[start..end]`; the lexer only cuts at character boundaries.
fn slice(line: &str, start: usize, end: usize) -> &str {
    line.get(start..end).unwrap_or_default()
}

/// Whitespace as defined by L-2.1.
const fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | 0x0b | 0x0c)
}

/// The end of the run of bytes matching `class` that starts at `from`.
fn run_end(bytes: &[u8], from: usize, class: impl Fn(u8) -> bool) -> usize {
    from + bytes
        .get(from..)
        .map_or(0, |rest| rest.iter().take_while(|&&b| class(b)).count())
}

fn skip_spaces(bytes: &[u8], from: usize) -> usize {
    run_end(bytes, from, is_space)
}

fn digits_end(bytes: &[u8], from: usize) -> usize {
    run_end(bytes, from, |b| b.is_ascii_digit())
}

fn find(bytes: &[u8], from: usize, target: u8) -> Option<usize> {
    let offset = bytes.get(from..)?.iter().position(|&b| b == target)?;
    Some(from + offset)
}

/// A number found by [`scan_number`].
struct Number {
    /// Where the sign or first digit is, after any whitespace.
    start: usize,
    /// Just past the last digit or point.
    end: usize,
    /// The value, or `None` if it does not fit a [`Decimal`] (L-5.2).
    value: Option<Decimal>,
}

/// An optional run of whitespace, an optional sign and a number
/// `digits[.[digits]]` or `.digits` starting at `from` (L-4.8), with its value
/// computed in the same pass.
fn scan_number(bytes: &[u8], from: usize) -> Option<Number> {
    /// Mantissas stay below this: 18 digits.
    const LIMIT: u64 = 1_000_000_000_000_000_000;

    let start = skip_spaces(bytes, from);
    let negative = bytes.get(start) == Some(&b'-');
    let mut at = start + usize::from(matches!(bytes.get(start), Some(b'+' | b'-')));
    // Below LIMIT before each step, so `× 10 + 9` stays below 10^19 < u64::MAX.
    let mut magnitude: u64 = 0;
    let mut fits = true;
    let mut digits = |at: &mut usize| {
        let first = *at;
        while let Some(&b) = bytes.get(*at) {
            if !b.is_ascii_digit() {
                break;
            }
            if fits {
                magnitude = magnitude * 10 + u64::from(b - b'0');
                fits = magnitude < LIMIT;
            }
            *at += 1;
        }
        *at - first
    };
    let integer_digits = digits(&mut at);
    let mut fraction_digits = 0;
    if bytes.get(at) == Some(&b'.')
        && (integer_digits > 0 || bytes.get(at + 1).is_some_and(u8::is_ascii_digit))
    {
        at += 1;
        fraction_digits = digits(&mut at);
    }
    if integer_digits + fraction_digits == 0 {
        return None;
    }
    let value = u8::try_from(fraction_digits)
        .ok()
        .filter(|_| fits)
        .zip(i64::try_from(magnitude).ok())
        .and_then(|(scale, magnitude)| {
            Decimal::new(if negative { -magnitude } else { magnitude }, scale)
        });
    Some(Number {
        start,
        end: at,
        value,
    })
}

/// The end of a variable's name in brackets (L-4.6), `[#name]` or
/// `[#name[…]]`, if one opens at `open`.
///
/// The inner group holds no brackets, so the scan stops at the next one: a
/// line of openings is still read in one pass.
fn bracketed_name_end(bytes: &[u8], open: usize) -> Option<usize> {
    let is = |at: usize, wanted: u8| bytes.get(at) == Some(&wanted);
    if !is(open, b'[') {
        return None;
    }
    let hash = skip_spaces(bytes, open + 1);
    let name = hash + 1;
    if !is(hash, b'#') || bytes.get(name)?.is_ascii_digit() {
        return None;
    }
    let mut end = run_end(bytes, name, |b| b.is_ascii_alphanumeric() || b == b'_');
    if end == name {
        return None;
    }
    if is(end, b'[') {
        let close = run_end(bytes, end + 1, |b| b != b'[' && b != b']');
        if !is(close, b']') {
            return None;
        }
        end = close + 1;
    }
    let close = skip_spaces(bytes, end);
    is(close, b']').then_some(close + 1)
}

/// The end of the bracketed group opening at `open`; brackets nest, and an
/// unclosed group runs to the end of the line.
fn brackets_end(bytes: &[u8], open: usize) -> usize {
    let mut depth = 0_usize;
    for (at, &b) in bytes.iter().enumerate().skip(open) {
        match b {
            b'[' => depth += 1,
            b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    bytes.len()
}

/// The end of a macro keyword at `start` (L-4.7), if one is there and is
/// followed by a digit, `[`, whitespace, `#` or the end of the line; `WH`, the
/// short form of `WHILE`, only before a `[`.
fn keyword_end(bytes: &[u8], start: usize) -> Option<usize> {
    let word = |at: usize, word: &[u8]| {
        let end = at + word.len();
        bytes
            .get(at..end)
            .is_some_and(|text| text.eq_ignore_ascii_case(word))
            .then_some(end)
    };
    let go_to = || word(start, b"GO").and_then(|go| word(skip_spaces(bytes, go), b"TO"));
    let short_while =
        || word(start, b"WH").filter(|&end| bytes.get(skip_spaces(bytes, end)) == Some(&b'['));
    let ends_keyword = |end: usize| match bytes.get(end) {
        None => true,
        Some(&b) => b.is_ascii_digit() || b == b'[' || b == b'#' || is_space(b),
    };
    // In the order of the reference's alternation: the first that matches and
    // is properly followed wins.
    [
        word(start, b"IF"),
        word(start, b"WHILE"),
        short_while(),
        word(start, b"GOTO"),
        go_to(),
        word(start, b"DO"),
        word(start, b"END"),
        word(start, b"THEN"),
        word(start, b"ELSE"),
    ]
    .into_iter()
    .flatten()
    .find(|&end| ends_keyword(end))
}

impl FusedIterator for Tokens<'_> {}

/// One token: a kind, its text in the line and, if something is wrong with it,
/// a diagnostic.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::tokens;
///
/// let fanuc = Dialect::fanuc_mill();
/// let token = tokens("X1.5", &fanuc).next().unwrap();
/// assert_eq!((token.text(), token.span()), ("X1.5", 0..4));
/// assert!(token.diagnostic().is_none());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token<'a> {
    kind: TokenKind<'a>,
    text: &'a str,
    start: usize,
    diagnostic: Option<DiagnosticCode>,
}

impl<'a> Token<'a> {
    /// A token from its parts, for the program store.
    pub(crate) const fn from_parts(
        kind: TokenKind<'a>,
        text: &'a str,
        start: usize,
        diagnostic: Option<DiagnosticCode>,
    ) -> Self {
        Self {
            kind,
            text,
            start,
            diagnostic,
        }
    }

    /// The diagnostic code alone, for the program store.
    pub(crate) const fn code(&self) -> Option<DiagnosticCode> {
        self.diagnostic
    }

    /// What the token is.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::{tokens, TokenKind};
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// let kinds: Vec<_> = tokens("/G0 ;rapid", &fanuc).map(|t| t.kind()).collect();
    /// assert!(matches!(kinds[..], [
    ///     TokenKind::Skip, TokenKind::Word { address: 'G', .. }, TokenKind::Space, TokenKind::Comment
    /// ]));
    /// ```
    #[must_use]
    pub const fn kind(&self) -> TokenKind<'a> {
        self.kind
    }

    /// The token's text, exactly as in the line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::tokens;
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// let texts: Vec<_> = tokens("G01X-1.5", &fanuc).map(|t| t.text()).collect();
    /// assert_eq!(texts, ["G01", "X-1.5"]);
    /// ```
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.text
    }

    /// The byte range of the token in the line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::tokens;
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// let line = "G0 X1";
    /// let x = tokens(line, &fanuc).nth(2).unwrap();
    /// assert_eq!(&line[x.span()], "X1");
    /// ```
    #[must_use]
    pub const fn span(&self) -> Range<usize> {
        self.start..self.start + self.text.len()
    }

    /// The problem with this token, if there is one.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::{tokens, DiagnosticCode};
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// let problems: Vec<_> = tokens("G0 X (no value", &fanuc)
    ///     .filter_map(|t| t.diagnostic())
    ///     .map(|d| d.code())
    ///     .collect();
    /// assert_eq!(problems, [DiagnosticCode::WordNoValue, DiagnosticCode::UnclosedComment]);
    /// ```
    #[must_use]
    pub fn diagnostic(&self) -> Option<Diagnostic> {
        self.diagnostic.map(|code| Diagnostic {
            code,
            span: self.span(),
        })
    }
}

/// The kind of a [`Token`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::{tokens, TokenKind};
///
/// let fanuc = Dialect::fanuc_mill();
/// let kind = |text| tokens(text, &fanuc).next().unwrap().kind();
/// assert!(matches!(kind("%"), TokenKind::Delimiter));
/// assert!(matches!(kind("#100=#101+1"), TokenKind::Macro));
/// assert!(matches!(kind("(CUT)"), TokenKind::Comment));
/// assert!(matches!(kind("@"), TokenKind::Other));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TokenKind<'a> {
    /// An address letter with a value: `G01`, `X-1.5`, `X#100`, `X[#1+2]`.
    Word {
        /// The address letter, in upper case.
        address: char,
        /// The value after the letter.
        value: Value<'a>,
    },
    /// A run of whitespace.
    Space,
    /// A `( … )` or `; …` comment, delimiters included.
    Comment,
    /// A block-skip mark with its optional level: `/`, `/3`.
    Skip,
    /// A program delimiter: `%`.
    Delimiter,
    /// A macro statement: `#100=#101+1`, `[#_ALM]=100`, `IF[#1GT0]GOTO10`.
    Macro,
    /// Text that is none of the above; it always has a diagnostic.
    Other,
}

/// The value of a [`TokenKind::Word`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::{tokens, TokenKind, Value};
///
/// let fanuc = Dialect::fanuc_mill();
/// let value = |text| match tokens(text, &fanuc).next().unwrap().kind() {
///     TokenKind::Word { value, .. } => value,
///     _ => unreachable!(),
/// };
/// assert!(matches!(value("X-1.5"), Value::Number(n) if n.to_string() == "-1.5"));
/// assert_eq!(value("Z-#100"), Value::Expression("-#100"));
/// assert_eq!(value("X1234567890123456789"), Value::OutOfRange("1234567890123456789"));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Value<'a> {
    /// A number: `X-1.5`.
    Number(Decimal),
    /// A macro variable or bracketed expression, with its sign: `-#100`, `[#1+2]`.
    Expression(&'a str),
    /// A number with more digits than [`Decimal`] holds, as written (sign
    /// included, spaces before it excluded). The token has the diagnostic
    /// [`DiagnosticCode::NumberOutOfRange`].
    OutOfRange(&'a str),
}

/// A problem found while lexing, and where it is.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::tokens;
///
/// let fanuc = Dialect::fanuc_mill();
/// let diagnostic = tokens("G0 (open", &fanuc).find_map(|t| t.diagnostic()).unwrap();
/// assert_eq!(diagnostic.to_string(), "3..8: unclosed-comment: comment has no closing parenthesis");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Diagnostic {
    code: DiagnosticCode,
    span: Range<usize>,
}

impl Diagnostic {
    /// What the problem is.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::{tokens, DiagnosticCode};
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// let diagnostic = tokens("G0 #X1", &fanuc).find_map(|t| t.diagnostic()).unwrap();
    /// assert_eq!(diagnostic.code(), DiagnosticCode::BadMacro);
    /// ```
    #[must_use]
    pub const fn code(&self) -> DiagnosticCode {
        self.code
    }

    /// The byte range of the token concerned, in the line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::tokens;
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// let line = "G0 X1 @";
    /// let diagnostic = tokens(line, &fanuc).find_map(|t| t.diagnostic()).unwrap();
    /// assert_eq!(&line[diagnostic.span()], "@");
    /// ```
    #[must_use]
    pub fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// How serious the problem is.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::{tokens, Severity};
    ///
    /// let fanuc = Dialect::fanuc_mill();
    /// let diagnostic = tokens("G0 X", &fanuc).find_map(|t| t.diagnostic()).unwrap();
    /// assert_eq!(diagnostic.severity(), Severity::Warning);
    /// ```
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.code.severity()
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}..{}: {}: {}",
            self.span.start,
            self.span.end,
            self.code,
            self.code.description()
        )
    }
}

/// How serious a diagnostic is: one of the lexer ([`Diagnostic`]), which
/// reports only warnings, or one of lint (feature `lint`). There are three,
/// and no others; the order of rank is error, warning, info, and `Ord`
/// follows it, the most serious being the greatest.
///
/// ```
/// use nclex::lex::{DiagnosticCode, Severity};
///
/// assert!(Severity::Error > Severity::Warning && Severity::Warning > Severity::Info);
/// assert_eq!(DiagnosticCode::UnexpectedChar.severity(), Severity::Warning);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Worth knowing; nothing is wrong with the text.
    Info,
    /// The text is unusual or probably wrong, but has a reading.
    Warning,
    /// The text cannot mean what it appears to mean; for lint, what a
    /// control would refuse. A program with an error is not clean.
    Error,
}

impl Severity {
    /// The severity's name: `"error"`, `"warning"` or `"info"`.
    ///
    /// ```
    /// use nclex::lex::Severity;
    ///
    /// assert_eq!(Severity::Info.as_str(), "info");
    /// assert_eq!(Severity::Error.to_string(), "error");
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The kinds of problem the lexer reports.
///
/// Each code has a stable kebab-case name ([`as_str`](Self::as_str)), which is
/// part of the public API: it never changes meaning.
///
/// ```
/// use nclex::lex::DiagnosticCode;
///
/// let code: DiagnosticCode = "word-no-value".parse()?;
/// assert_eq!(code, DiagnosticCode::WordNoValue);
/// assert_eq!(code.to_string(), "word-no-value");
/// # Ok::<(), nclex::lex::UnknownCode>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum DiagnosticCode {
    /// `unclosed-comment`: a `(` comment without `)`; it runs to the end of the
    /// line.
    UnclosedComment,
    /// `bad-macro`: `#` not followed by a variable number, `[` or a variable
    /// name the dialect gives.
    BadMacro,
    /// `word-no-value`: an address letter, or run of letters, without a value.
    WordNoValue,
    /// `unexpected-char`: a character that starts no token.
    UnexpectedChar,
    /// `number-out-of-range`: a number with more digits than [`Decimal`] holds.
    NumberOutOfRange,
}

impl DiagnosticCode {
    const ALL: [Self; 5] = [
        Self::UnclosedComment,
        Self::BadMacro,
        Self::WordNoValue,
        Self::UnexpectedChar,
        Self::NumberOutOfRange,
    ];

    /// The code as a small number, for the program store: 1 to 5.
    pub(crate) const fn to_u8(self) -> u8 {
        match self {
            Self::UnclosedComment => 1,
            Self::BadMacro => 2,
            Self::WordNoValue => 3,
            Self::UnexpectedChar => 4,
            Self::NumberOutOfRange => 5,
        }
    }

    /// The code [`to_u8`](Self::to_u8) gave this number, if any.
    pub(crate) const fn from_u8(n: u8) -> Option<Self> {
        match n {
            1 => Some(Self::UnclosedComment),
            2 => Some(Self::BadMacro),
            3 => Some(Self::WordNoValue),
            4 => Some(Self::UnexpectedChar),
            5 => Some(Self::NumberOutOfRange),
            _ => None,
        }
    }

    /// The stable name of the code.
    ///
    /// ```
    /// use nclex::lex::DiagnosticCode;
    ///
    /// assert_eq!(DiagnosticCode::NumberOutOfRange.as_str(), "number-out-of-range");
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnclosedComment => "unclosed-comment",
            Self::BadMacro => "bad-macro",
            Self::WordNoValue => "word-no-value",
            Self::UnexpectedChar => "unexpected-char",
            Self::NumberOutOfRange => "number-out-of-range",
        }
    }

    /// How serious problems of this kind are.
    ///
    /// ```
    /// use nclex::lex::{DiagnosticCode, Severity};
    ///
    /// assert_eq!(DiagnosticCode::UnclosedComment.severity(), Severity::Warning);
    /// ```
    #[must_use]
    pub const fn severity(self) -> Severity {
        Severity::Warning
    }

    /// A one-line description of the problem.
    ///
    /// ```
    /// use nclex::lex::DiagnosticCode;
    ///
    /// assert_eq!(DiagnosticCode::WordNoValue.description(), "address without a value");
    /// ```
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::UnclosedComment => "comment has no closing parenthesis",
            Self::BadMacro => {
                "'#' is not followed by a variable number, '[' or a variable name of the dialect"
            }
            Self::WordNoValue => "address without a value",
            Self::UnexpectedChar => "unexpected character",
            Self::NumberOutOfRange => "number has more than 18 digits",
        }
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for DiagnosticCode {
    type Err = UnknownCode;

    fn from_str(name: &str) -> Result<Self, UnknownCode> {
        Self::ALL
            .into_iter()
            .find(|code| code.as_str() == name)
            .ok_or(UnknownCode)
    }
}

/// The text is not the name of a [`DiagnosticCode`].
///
/// ```
/// use nclex::lex::{DiagnosticCode, UnknownCode};
///
/// assert_eq!("no-such-code".parse::<DiagnosticCode>(), Err(UnknownCode));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnknownCode;

impl fmt::Display for UnknownCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown diagnostic code")
    }
}

impl core::error::Error for UnknownCode {}
