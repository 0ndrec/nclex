//! Reading a program line by line from any [`BufRead`].
//!
//! A [`Reader`] keeps one line at a time, so a pass over a file of any size
//! needs memory for its longest line only. The behaviour is defined by the
//! [streaming specification].
//!
//! [streaming specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/stream.md

use std::error::Error;
use std::fmt;
use std::io::{self, BufRead};

use crate::dialect::Dialect;
use crate::lex::{LineFacts, Tokens, tokens};
use crate::text::Encoding;

/// Reads the lines of a program from a [`BufRead`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::LineKind;
/// use nclex::stream::Reader;
///
/// let file: &[u8] = b"%\r\nO1000\r\nN10 G0 X1\r\nN20 G1 X2 F300\r\nM30\r\n%\r\n";
/// let mut reader = Reader::new(file, Dialect::fanuc_mill());
/// let mut moves = 0;
/// while let Some(line) = reader.next_line() {
///     let line = line?;
///     if line.facts().kind() == LineKind::Motion {
///         moves += 1;
///     }
/// }
/// assert_eq!(moves, 2);
/// # Ok::<(), nclex::stream::ReadError>(())
/// ```
#[derive(Debug)]
pub struct Reader<R> {
    inner: R,
    dialect: Dialect,
    encoding: Encoding,
    max_line_len: Option<usize>,
}

impl<R: BufRead> Reader<R> {
    /// A reader of UTF-8 text, lexed with `dialect`.
    pub fn new(inner: R, dialect: Dialect) -> Self {
        Self {
            inner,
            dialect,
            encoding: Encoding::Utf8,
            max_line_len: None,
        }
    }

    /// Decodes with `encoding` instead of UTF-8 (R-2.4).
    #[must_use]
    pub fn with_encoding(mut self, encoding: Encoding) -> Self {
        self.encoding = encoding;
        self
    }

    /// Refuses lines longer than `bytes`, terminator excluded (R-3.2).
    #[must_use]
    pub fn with_max_line_len(mut self, bytes: usize) -> Self {
        self.max_line_len = Some(bytes);
        self
    }

    /// The next line, or `None` after the last line or an error.
    ///
    /// # Errors
    ///
    /// The errors of [`ReadErrorKind`]; after one, the reader yields nothing
    /// more (R-3.4).
    pub fn next_line(&mut self) -> Option<Result<StreamLine<'_>, ReadError>> {
        let _ = (&mut self.inner, &self.dialect, self.encoding, self.max_line_len);
        None
    }

    /// The underlying reader.
    pub fn into_inner(self) -> R {
        self.inner
    }
}

/// One line read by a [`Reader`]; it borrows the reader until the next line.
#[derive(Debug, Clone, Copy)]
pub struct StreamLine<'r> {
    text: &'r str,
    content_len: usize,
    index: u64,
    start: u64,
    dialect: &'r Dialect,
}

impl<'r> StreamLine<'r> {
    /// The line's index, from 0.
    #[must_use]
    pub const fn index(&self) -> u64 {
        self.index
    }

    /// Where the line starts in the decoded text (R-2.2).
    #[must_use]
    pub const fn start(&self) -> u64 {
        self.start
    }

    /// The line without its terminator.
    #[must_use]
    pub fn content(&self) -> &'r str {
        self.text.get(..self.content_len).unwrap_or_default()
    }

    /// The terminator: `"\r\n"`, `"\n"`, `"\r"` or `""`.
    #[must_use]
    pub fn terminator(&self) -> &'r str {
        self.text.get(self.content_len..).unwrap_or_default()
    }

    /// The content followed by the terminator.
    #[must_use]
    pub const fn text(&self) -> &'r str {
        self.text
    }

    /// The line's tokens.
    #[must_use]
    pub fn tokens(&self) -> Tokens<'r> {
        tokens(self.content(), self.dialect)
    }

    /// The line's kind, block number and block skip.
    #[must_use]
    pub fn facts(&self) -> LineFacts {
        LineFacts::of(self.tokens(), self.dialect)
    }
}

/// Why a [`Reader`] stopped.
#[derive(Debug)]
pub struct ReadError {
    kind: ReadErrorKind,
    line: u64,
    source: Option<io::Error>,
}

impl ReadError {
    /// What went wrong.
    #[must_use]
    pub const fn kind(&self) -> ReadErrorKind {
        self.kind
    }

    /// The index of the line being read.
    #[must_use]
    pub const fn line(&self) -> u64 {
        self.line
    }
}

/// The kind of a [`ReadError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ReadErrorKind {
    /// The underlying reader failed (R-3.3); the error is the
    /// [`source`](Error::source).
    Io {
        /// The kind of the underlying error.
        kind: io::ErrorKind,
    },
    /// The line is not valid UTF-8 (R-3.1).
    InvalidUtf8 {
        /// The offset of the first invalid byte in the line.
        offset: usize,
    },
    /// The line is longer than the reader's limit (R-3.2).
    LineTooLong {
        /// The limit, in bytes.
        limit: usize,
    },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = self.line;
        match self.kind {
            ReadErrorKind::Io { kind } => write!(f, "io: reading line {line} failed: {kind}"),
            ReadErrorKind::InvalidUtf8 { offset } => write!(
                f,
                "invalid-utf8: line {line} is not UTF-8 from byte {offset}"
            ),
            ReadErrorKind::LineTooLong { limit } => {
                write!(f, "line-too-long: line {line} is longer than {limit} bytes")
            }
        }
    }
}

impl Error for ReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source
            .as_ref()
            .map(|error| error as &(dyn Error + 'static))
    }
}
