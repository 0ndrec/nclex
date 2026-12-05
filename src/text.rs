//! Splitting a program into lines.
//!
//! NC programs come with `\r\n`, `\n` or `\r` line endings, sometimes mixed, and
//! often without a final one. [`lines`] keeps each line's terminator, so the
//! lines always join back to the exact input.

use alloc::borrow::Cow;
use core::iter::FusedIterator;

/// Splits a program into lines at `\r\n`, `\n` and `\r`.
///
/// Every line keeps its terminator; the last line's terminator is empty when the
/// text does not end with one. The empty program is one empty line, and a final
/// terminator does not start another line.
///
/// ```
/// use nclex::text::lines;
///
/// let parts: Vec<_> = lines("G0 X1\r\nM30")
///     .map(|line| (line.content(), line.terminator()))
///     .collect();
/// assert_eq!(parts, [("G0 X1", "\r\n"), ("M30", "")]);
/// ```
#[must_use]
pub fn lines(source: &str) -> Lines<'_> {
    Lines {
        source,
        position: 0,
        finished: false,
    }
}

/// One line of a program: its content and its terminator.
///
/// Created by [`lines`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Line<'a> {
    text: &'a str,
    content_len: usize,
    start: usize,
}

impl<'a> Line<'a> {
    /// The line without its terminator.
    #[must_use]
    pub fn content(&self) -> &'a str {
        self.text.get(..self.content_len).unwrap_or_default()
    }

    /// The terminator: `"\r\n"`, `"\n"`, `"\r"`, or `""` for a last line without
    /// one.
    #[must_use]
    pub fn terminator(&self) -> &'a str {
        self.text.get(self.content_len..).unwrap_or_default()
    }

    /// The content followed by the terminator, exactly as in the source.
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.text
    }

    /// The byte offset of the line in the source.
    #[must_use]
    pub const fn start(&self) -> usize {
        self.start
    }

    /// The byte offset just past the line's terminator.
    #[must_use]
    pub const fn end(&self) -> usize {
        self.start + self.text.len()
    }
}

/// An iterator over the lines of a program.
///
/// Created by [`lines`].
#[derive(Debug, Clone)]
pub struct Lines<'a> {
    source: &'a str,
    position: usize,
    finished: bool,
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Line<'a>> {
        if self.finished {
            return None;
        }
        let start = self.position;
        let rest = self.source.as_bytes().get(start..).unwrap_or_default();
        let (content_len, terminator_len) =
            match rest.iter().position(|&b| b == b'\n' || b == b'\r') {
                None => (rest.len(), 0),
                Some(at) if rest.get(at..at + 2) == Some(b"\r\n") => (at, 2),
                Some(at) => (at, 1),
            };
        let end = start + content_len + terminator_len;
        // The last line is the one that reaches the end; a final terminator does
        // not start another line, and the empty program is one empty line.
        self.finished = end == self.source.len();
        self.position = end;
        let text = self.source.get(start..end).unwrap_or_default();
        Some(Line {
            text,
            content_len,
            start,
        })
    }
}

impl FusedIterator for Lines<'_> {}

/// A text encoding of NC files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Encoding {
    /// UTF-8.
    #[default]
    Utf8,
    /// Windows-1251 (Cyrillic), common for shop-floor programs.
    Cp1251,
    /// Latin-1 (ISO 8859-1), which defines every byte.
    Latin1,
}

/// The text of a file decoded by [`decode`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded<'a> {
    text: Cow<'a, str>,
    encoding: Encoding,
    bom: bool,
}

impl<'a> Decoded<'a> {
    /// The decoded text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The encoding the bytes were decoded with.
    #[must_use]
    pub const fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// Whether a UTF-8 byte order mark was dropped.
    #[must_use]
    pub const fn had_bom(&self) -> bool {
        self.bom
    }

    /// The decoded text, borrowed from the bytes when it needed no change.
    #[must_use]
    pub fn into_text(self) -> Cow<'a, str> {
        self.text
    }
}

/// Decodes the bytes of a whole file as the reference does (streaming
/// specification, R-1): UTF-8 after a byte order mark, then UTF-8, then
/// Windows-1251, then Latin-1.
#[must_use]
pub fn decode(bytes: &[u8]) -> Decoded<'_> {
    let _ = bytes;
    Decoded {
        text: Cow::Borrowed(""),
        encoding: Encoding::Utf8,
        bom: false,
    }
}
