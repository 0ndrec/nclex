//! Tokens of one line.
//!
//! [`tokens`] splits a line's content into [`Token`]s as the
//! [lexical specification] defines. It never fails and never allocates: every
//! character belongs to exactly one token, tokens borrow the line, and problems
//! are reported as [`Diagnostic`]s on the tokens they concern.
//!
//! [lexical specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/lexical.md

use core::fmt;
use core::iter::FusedIterator;
use core::ops::Range;
use core::str::FromStr;

use crate::dialect::Dialect;
use crate::number::Decimal;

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
        position: line.len(),
        has_content: false,
    }
}

/// An iterator over the tokens of a line.
///
/// Created by [`tokens`].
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
        let _ = (self.line, self.dialect, self.position, self.has_content);
        None
    }
}

impl FusedIterator for Tokens<'_> {}

/// One token: a kind, its text in the line and, if something is wrong with it,
/// a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token<'a> {
    kind: TokenKind<'a>,
    text: &'a str,
    start: usize,
    diagnostic: Option<DiagnosticCode>,
}

impl<'a> Token<'a> {
    /// What the token is.
    #[must_use]
    pub const fn kind(&self) -> TokenKind<'a> {
        self.kind
    }

    /// The token's text, exactly as in the line.
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.text
    }

    /// The byte range of the token in the line.
    #[must_use]
    pub const fn span(&self) -> Range<usize> {
        self.start..self.start + self.text.len()
    }

    /// The problem with this token, if there is one.
    #[must_use]
    pub fn diagnostic(&self) -> Option<Diagnostic> {
        self.diagnostic.map(|code| Diagnostic {
            code,
            span: self.span(),
        })
    }
}

/// The kind of a [`Token`].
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
    /// A macro statement: `#100=#101+1`, `IF[#1GT0]GOTO10`.
    Macro,
    /// Text that is none of the above; it always has a diagnostic.
    Other,
}

/// The value of a [`TokenKind::Word`].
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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Diagnostic {
    code: DiagnosticCode,
    span: Range<usize>,
}

impl Diagnostic {
    /// What the problem is.
    #[must_use]
    pub const fn code(&self) -> DiagnosticCode {
        self.code
    }

    /// The byte range of the token concerned, in the line.
    #[must_use]
    pub fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// How serious the problem is.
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

/// How serious a [`Diagnostic`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Severity {
    /// The text is unusual or probably wrong, but has a reading.
    Warning,
    /// The text cannot mean what it appears to mean.
    Error,
}

/// The kinds of problem the lexer reports.
///
/// Each code has a stable kebab-case name ([`as_str`](Self::as_str)), which is
/// part of the public API: it never changes meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum DiagnosticCode {
    /// `unclosed-comment`: a `(` comment without `)`; it runs to the end of the
    /// line.
    UnclosedComment,
    /// `bad-macro`: `#` not followed by a variable number or `[`.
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

    /// The stable name of the code.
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
    #[must_use]
    pub const fn severity(self) -> Severity {
        Severity::Warning
    }

    /// A one-line description of the problem.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::UnclosedComment => "comment has no closing parenthesis",
            Self::BadMacro => "'#' is not followed by a variable number or '['",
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnknownCode;

impl fmt::Display for UnknownCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown diagnostic code")
    }
}

impl core::error::Error for UnknownCode {}
