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
use crate::text::{BOM, Encoding, decode_byte};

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
    /// The bytes of the line being read. With UTF-8 the same allocation moves
    /// between `raw` and `text`, so there is one buffer.
    raw: Vec<u8>,
    /// The decoded line last yielded.
    text: String,
    /// The index of the next line.
    index: u64,
    /// Where the next line starts in the decoded text.
    start: u64,
    /// A line ended with `\r`; a `\n` may still follow in the next read.
    after_cr: bool,
    /// The input is exhausted, or an error was reported.
    done: bool,
}

impl<R: BufRead> Reader<R> {
    /// A reader of UTF-8 text, lexed with `dialect`.
    pub fn new(inner: R, dialect: Dialect) -> Self {
        Self {
            inner,
            dialect,
            encoding: Encoding::Utf8,
            max_line_len: None,
            raw: Vec::new(),
            text: String::new(),
            index: 0,
            start: 0,
            after_cr: false,
            done: false,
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
        if self.done {
            return None;
        }
        match self.read_line() {
            Ok(true) => {
                let (index, start) = (self.index, self.start);
                self.index += 1;
                self.start += u64::try_from(self.text.len()).unwrap_or(u64::MAX);
                let content_len = self.text.len() - terminator_len(self.text.as_bytes());
                Some(Ok(StreamLine {
                    text: &self.text,
                    content_len,
                    index,
                    start,
                    dialect: &self.dialect,
                }))
            }
            Ok(false) => {
                self.done = true;
                None
            }
            Err(error) => {
                self.done = true;
                Some(Err(error))
            }
        }
    }

    /// The underlying reader.
    pub fn into_inner(self) -> R {
        self.inner
    }

    /// Reads and decodes the next line into `text`; `false` at the end.
    fn read_line(&mut self) -> Result<bool, ReadError> {
        let mut raw = core::mem::take(&mut self.raw);
        if self.encoding == Encoding::Utf8 && raw.capacity() < self.text.capacity() {
            raw = core::mem::take(&mut self.text).into_bytes();
        }
        raw.clear();
        let read = self.fill(&mut raw);
        let result = read.and_then(|()| {
            if raw.is_empty() && self.index > 0 {
                return Ok(false);
            }
            self.decode(&mut raw).map(|()| true)
        });
        self.raw = raw;
        result
    }

    /// Reads the bytes of one line, terminator included, into `raw`.
    fn fill(&mut self, raw: &mut Vec<u8>) -> Result<(), ReadError> {
        loop {
            let buffer = match self.inner.fill_buf() {
                Ok(buffer) => buffer,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    return Err(ReadError {
                        kind: ReadErrorKind::Io { kind: error.kind() },
                        line: self.index,
                        source: Some(error),
                    });
                }
            };
            if self.after_cr {
                // The line ended with `\r`; a `\n` right after it belongs to it.
                self.after_cr = false;
                if buffer.first() == Some(&b'\n') {
                    raw.push(b'\n');
                    self.inner.consume(1);
                }
                return Ok(());
            }
            if buffer.is_empty() {
                return Ok(()); // the end of the input
            }
            let found = buffer.iter().position(|&b| b == b'\n' || b == b'\r');
            let content = raw.len() + found.unwrap_or(buffer.len());
            if let Some(limit) = self.max_line_len.filter(|&limit| content > limit) {
                return Err(ReadError {
                    kind: ReadErrorKind::LineTooLong { limit },
                    line: self.index,
                    source: None,
                });
            }
            let taken = found.map_or(buffer.len(), |at| at + 1);
            raw.extend_from_slice(buffer.get(..taken).unwrap_or_default());
            let terminator = found.and_then(|at| buffer.get(at)).copied();
            self.inner.consume(taken);
            match terminator {
                Some(b'\n') => return Ok(()),
                Some(_) => self.after_cr = true,
                None => {}
            }
        }
    }

    /// Decodes the line's bytes into `text`.
    fn decode(&mut self, raw: &mut Vec<u8>) -> Result<(), ReadError> {
        if self.encoding != Encoding::Utf8 {
            self.text.clear();
            self.text
                .extend(raw.iter().map(|&byte| decode_byte(byte, self.encoding)));
            return Ok(());
        }
        if self.index == 0 && raw.starts_with(BOM) {
            raw.drain(..BOM.len());
        }
        match String::from_utf8(core::mem::take(raw)) {
            Ok(text) => {
                self.text = text;
                Ok(())
            }
            Err(error) => {
                let offset = error.utf8_error().valid_up_to();
                *raw = error.into_bytes();
                Err(ReadError {
                    kind: ReadErrorKind::InvalidUtf8 { offset },
                    line: self.index,
                    source: None,
                })
            }
        }
    }
}

/// The length of the line terminator at the end of a line's bytes.
fn terminator_len(text: &[u8]) -> usize {
    match text {
        [.., b'\r', b'\n'] => 2,
        [.., b'\r' | b'\n'] => 1,
        _ => 0,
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
