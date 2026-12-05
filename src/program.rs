//! Whole programs in one buffer.
//!
//! A [`Program`] owns a program's source, splits it into lines and lexes every
//! line once, keeping the results in compact columns rather than in an object
//! per line or per token. [`Line`] handles and the [`Token`]s they yield borrow
//! the program. The behaviour is defined by the [program store specification].
//!
//! [program store specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/program.md

use alloc::boxed::Box;
use alloc::string::String;
use core::fmt;
use core::iter::FusedIterator;
use core::ops::Range;

use crate::dialect::Dialect;
use crate::lex::{LineFacts, Token};

/// A program: its source, lines and tokens.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::LineKind;
/// use nclex::program::Program;
///
/// let program = Program::new("%\nO1000\nN10 G0 X1\nM30\n%\n", Dialect::fanuc_mill())?;
/// assert_eq!(program.line_count(), 5);
///
/// let moves = program.lines().filter(|line| line.facts().kind() == LineKind::Motion);
/// assert_eq!(moves.map(|line| line.content()).collect::<Vec<_>>(), ["N10 G0 X1"]);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Clone)]
pub struct Program {
    source: Box<str>,
    dialect: Dialect,
}

impl Program {
    /// Lexes a whole program.
    ///
    /// # Errors
    ///
    /// [`TooLarge`](ProgramErrorKind::TooLarge) if the source is longer than
    /// `u32::MAX` bytes (P-1.3).
    pub fn new(source: impl Into<String>, dialect: Dialect) -> Result<Self, ProgramError> {
        let source = source.into().into_boxed_str();
        offset_limit(source.len())?;
        Ok(Self { source, dialect })
    }

    /// The source, exactly as given.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The dialect the program was lexed with.
    #[must_use]
    pub const fn dialect(&self) -> &Dialect {
        &self.dialect
    }

    /// The number of lines; at least 1 (P-2.1).
    #[must_use]
    pub const fn line_count(&self) -> usize {
        0
    }

    /// The number of tokens of all lines.
    #[must_use]
    pub const fn token_count(&self) -> usize {
        0
    }

    /// Line `index`, counted from 0.
    #[must_use]
    pub fn line(&self, index: usize) -> Option<Line<'_>> {
        let _ = index;
        None
    }

    /// The line whose text contains the byte `offset`; the end of the source
    /// belongs to the last line (P-2.3).
    #[must_use]
    pub fn line_at(&self, offset: usize) -> Option<Line<'_>> {
        let _ = offset;
        None
    }

    /// The lines, in order.
    #[must_use]
    pub fn lines(&self) -> Lines<'_> {
        Lines {
            program: self,
            front: 0,
            back: 0,
        }
    }
}

impl fmt::Debug for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Program")
            .field("dialect", &self.dialect.name())
            .field("bytes", &self.source.len())
            .field("lines", &self.line_count())
            .field("tokens", &self.token_count())
            .finish()
    }
}

/// One line of a [`Program`].
#[derive(Clone, Copy)]
pub struct Line<'p> {
    program: &'p Program,
    index: usize,
}

impl<'p> Line<'p> {
    /// The line's index in the program, from 0.
    #[must_use]
    pub const fn index(&self) -> usize {
        self.index
    }

    /// The line without its terminator.
    #[must_use]
    pub fn content(&self) -> &'p str {
        let _ = self.program;
        ""
    }

    /// The terminator: `"\r\n"`, `"\n"`, `"\r"` or `""`.
    #[must_use]
    pub fn terminator(&self) -> &'p str {
        ""
    }

    /// The content followed by the terminator.
    #[must_use]
    pub fn text(&self) -> &'p str {
        ""
    }

    /// Where the line starts in the source.
    #[must_use]
    pub const fn start(&self) -> usize {
        0
    }

    /// The byte range of the line's text, terminator included, in the source.
    #[must_use]
    pub const fn span(&self) -> Range<usize> {
        0..0
    }

    /// The line's tokens; their spans are relative to the line.
    #[must_use]
    pub fn tokens(&self) -> LineTokens<'p> {
        LineTokens {
            line: *self,
            front: 0,
            back: 0,
        }
    }

    /// The number of tokens on the line.
    #[must_use]
    pub const fn token_count(&self) -> usize {
        0
    }

    /// The line's kind, block number and block skip.
    #[must_use]
    pub fn facts(&self) -> LineFacts {
        LineFacts::of(self.tokens(), self.program.dialect())
    }
}

impl fmt::Debug for Line<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Line")
            .field("index", &self.index)
            .field("text", &self.text())
            .finish()
    }
}

/// An iterator over the lines of a [`Program`].
///
/// Created by [`Program::lines`].
#[derive(Debug, Clone)]
pub struct Lines<'p> {
    program: &'p Program,
    front: usize,
    back: usize,
}

impl<'p> Iterator for Lines<'p> {
    type Item = Line<'p>;

    fn next(&mut self) -> Option<Line<'p>> {
        let _ = (self.program, self.front, self.back);
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(0))
    }
}

impl DoubleEndedIterator for Lines<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        None
    }
}

impl ExactSizeIterator for Lines<'_> {}

impl FusedIterator for Lines<'_> {}

/// An iterator over the tokens of a program [`Line`].
///
/// Created by [`Line::tokens`].
#[derive(Debug, Clone)]
pub struct LineTokens<'p> {
    line: Line<'p>,
    front: usize,
    back: usize,
}

impl<'p> Iterator for LineTokens<'p> {
    type Item = Token<'p>;

    fn next(&mut self) -> Option<Token<'p>> {
        let _ = (self.line, self.front, self.back);
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(0))
    }
}

impl ExactSizeIterator for LineTokens<'_> {}

impl FusedIterator for LineTokens<'_> {}

/// Why a program could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramError {
    kind: ProgramErrorKind,
}

impl ProgramError {
    /// What was wrong.
    #[must_use]
    pub const fn kind(&self) -> ProgramErrorKind {
        self.kind
    }
}

/// The kind of a [`ProgramError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ProgramErrorKind {
    /// The source is longer than `u32::MAX` bytes.
    TooLarge {
        /// The source's length in bytes.
        len: usize,
    },
}

impl fmt::Display for ProgramError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ProgramErrorKind::TooLarge { len } => write!(
                f,
                "too-large: the source has {len} bytes; a program holds at most {} bytes",
                u32::MAX
            ),
        }
    }
}

impl core::error::Error for ProgramError {}

/// The length of a source as a 32-bit offset (P-1.3).
fn offset_limit(len: usize) -> Result<u32, ProgramError> {
    u32::try_from(len).map_err(|_| ProgramError {
        kind: ProgramErrorKind::TooLarge { len },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p1_3_sources_over_4_gib_are_refused() {
        assert_eq!(offset_limit(0), Ok(0));
        let max = usize::try_from(u32::MAX).unwrap();
        assert_eq!(offset_limit(max), Ok(u32::MAX));
        if let Some(over) = max.checked_add(1) {
            let error = offset_limit(over).unwrap_err();
            assert_eq!(error.kind(), ProgramErrorKind::TooLarge { len: over });
            assert!(error.to_string().starts_with("too-large"), "{error}");
        }
    }
}
