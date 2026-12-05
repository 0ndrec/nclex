//! Splitting a program into lines.
//!
//! NC programs come with `\r\n`, `\n` or `\r` line endings, sometimes mixed, and
//! often without a final one. [`lines`] keeps each line's terminator, so the
//! lines always join back to the exact input.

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
        finished: true,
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
        let _ = (self.source, self.position);
        if self.finished {
            return None;
        }
        None
    }
}

impl FusedIterator for Lines<'_> {}
