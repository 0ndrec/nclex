//! Finding text, words, codes, tool changes, motion modes and blocks in the
//! lines of a [`Program`](crate::program::Program).
//!
//! Queries read lines lazily, in order, and allocate nothing per line or per
//! match. The behaviour is defined by the [query specification].
//!
//! [query specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/query.md

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;

use crate::number::Decimal;
use crate::program::{Line, Lines};

/// What to look for: text, a word or a G/M code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pattern: Pattern,
    case_sensitive: bool,
    in_comments: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pattern {
    Text(Box<str>),
    Word {
        address: char,
        values: Vec<Decimal>,
        min: Option<Decimal>,
        max: Option<Decimal>,
    },
}

impl Query {
    /// Occurrences of `literal` in line contents (S-2.1).
    pub fn text(literal: impl Into<String>) -> Self {
        Self {
            pattern: Pattern::Text(literal.into().into_boxed_str()),
            case_sensitive: false,
            in_comments: false,
        }
    }

    /// Words with `address`, in either case (S-2.4).
    #[must_use]
    pub fn word(address: char) -> Self {
        Self {
            pattern: Pattern::Word {
                address: address.to_ascii_uppercase(),
                values: Vec::new(),
                min: None,
                max: None,
            },
            case_sensitive: false,
            in_comments: false,
        }
    }

    /// The words of a G or M code such as `G01` or `M8` (S-2.5).
    ///
    /// # Errors
    ///
    /// [`BadCode`](QueryErrorKind::BadCode) unless `code` is `G` or `M` and a
    /// number.
    pub fn code(code: &str) -> Result<Self, QueryError> {
        let _ = code;
        Ok(Self::word('G'))
    }

    /// Whether text matches letters in their case only (S-2.2).
    #[must_use]
    pub const fn case_sensitive(mut self, yes: bool) -> Self {
        self.case_sensitive = yes;
        self
    }

    /// Whether text inside comments counts (S-2.3).
    #[must_use]
    pub const fn in_comments(mut self, yes: bool) -> Self {
        self.in_comments = yes;
        self
    }

    /// Also matches words of this value (S-2.4); text queries ignore it.
    #[must_use]
    pub fn value(mut self, value: Decimal) -> Self {
        if let Pattern::Word { values, .. } = &mut self.pattern {
            values.push(value);
        }
        self
    }

    /// Matches words of at least this value (S-2.4); text queries ignore it.
    #[must_use]
    pub fn min(mut self, value: Decimal) -> Self {
        if let Pattern::Word { min, .. } = &mut self.pattern {
            *min = Some(value);
        }
        self
    }

    /// Matches words of at most this value (S-2.4); text queries ignore it.
    #[must_use]
    pub fn max(mut self, value: Decimal) -> Self {
        if let Pattern::Word { max, .. } = &mut self.pattern {
            *max = Some(value);
        }
        self
    }

    /// The matches in `lines`, in order (S-2.6).
    #[must_use]
    pub fn find<'p, 'q>(&'q self, lines: Lines<'p>) -> Matches<'p, 'q> {
        Matches { query: self, lines }
    }
}

/// An iterator over the matches of a [`Query`].
///
/// Created by [`Query::find`].
#[derive(Debug, Clone)]
pub struct Matches<'p, 'q> {
    query: &'q Query,
    lines: Lines<'p>,
}

impl<'p> Iterator for Matches<'p, '_> {
    type Item = Match<'p>;

    fn next(&mut self) -> Option<Match<'p>> {
        let _ = (self.query, &self.lines);
        None
    }
}

/// One match of a [`Query`].
#[derive(Debug, Clone)]
pub struct Match<'p> {
    line: Line<'p>,
    span: Range<usize>,
    text: &'p str,
}

impl<'p> Match<'p> {
    /// The line of the match.
    #[must_use]
    pub const fn line(&self) -> Line<'p> {
        self.line
    }

    /// Where the match is in the line's content, in bytes.
    #[must_use]
    pub fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// The matched text.
    #[must_use]
    pub const fn text(&self) -> &'p str {
        self.text
    }

    /// The block number of the match's line (L-6.1).
    #[must_use]
    pub fn block_number(&self) -> Option<i64> {
        self.line.facts().block_number()
    }
}

/// A line that changes the tool, and the tool it selects.
#[derive(Debug, Clone, Copy)]
pub struct ToolChange<'p> {
    line: Line<'p>,
    tool: Option<i64>,
}

impl<'p> ToolChange<'p> {
    /// The line.
    #[must_use]
    pub const fn line(&self) -> Line<'p> {
        self.line
    }

    /// The tool, or `None` when the word's value is not an integer.
    #[must_use]
    pub const fn tool(&self) -> Option<i64> {
        self.tool
    }
}

/// The lines in `lines` that change the tool, the tool being the first word
/// with `address` on a line (S-3.1).
#[must_use]
pub fn tool_changes(lines: Lines<'_>, address: char) -> ToolChanges<'_> {
    ToolChanges {
        lines,
        address: address.to_ascii_uppercase(),
        changed: false,
        last: None,
    }
}

/// An iterator over tool changes.
///
/// Created by [`tool_changes`].
#[derive(Debug, Clone)]
pub struct ToolChanges<'p> {
    lines: Lines<'p>,
    address: char,
    /// Whether there was a change yet.
    changed: bool,
    /// The tool of the last change.
    last: Option<i64>,
}

impl<'p> Iterator for ToolChanges<'p> {
    type Item = ToolChange<'p>;

    fn next(&mut self) -> Option<ToolChange<'p>> {
        let _ = (&self.lines, self.address, self.changed, self.last);
        None
    }
}

/// The lines in `lines` with a `G0`, `G1`, `G2` or `G3` word (S-3.2).
#[must_use]
pub fn motion_mode_lines(lines: Lines<'_>) -> MotionModeLines<'_> {
    MotionModeLines { lines }
}

/// An iterator over the lines that set a motion mode.
///
/// Created by [`motion_mode_lines`].
#[derive(Debug, Clone)]
pub struct MotionModeLines<'p> {
    lines: Lines<'p>,
}

impl<'p> Iterator for MotionModeLines<'p> {
    type Item = Line<'p>;

    fn next(&mut self) -> Option<Line<'p>> {
        let _ = &self.lines;
        None
    }
}

/// The first line in `lines` with block number `number` (S-3.3).
#[must_use]
pub fn block(lines: Lines<'_>, number: i64) -> Option<Line<'_>> {
    let _ = (lines, number);
    None
}

/// Why a query could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryError {
    kind: QueryErrorKind,
}

impl QueryError {
    /// What was wrong.
    #[must_use]
    pub const fn kind(&self) -> QueryErrorKind {
        self.kind
    }
}

/// The kind of a [`QueryError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum QueryErrorKind {
    /// The code is not `G` or `M` followed by a number (S-2.5).
    BadCode,
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            QueryErrorKind::BadCode => f.write_str(
                "bad-code: expected G or M and a number of at most 18 digits, such as G01 or M8",
            ),
        }
    }
}

impl core::error::Error for QueryError {}
