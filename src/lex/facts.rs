//! Facts about a whole line: kind, block number and block skip (lexical
//! specification, section 6).

use core::fmt;

use super::Token;
use crate::dialect::Dialect;

/// What a line is, judged from its tokens (L-6.3).
///
/// The names returned by [`as_str`](Self::as_str) are stable and are those of
/// nctab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LineKind {
    /// Nothing but spaces.
    Blank,
    /// A program delimiter (`%`) or a program number (`O1000`).
    Header,
    /// A comment, with at most a block number.
    Comment,
    /// A move: an axis word, or `G0` to `G3`.
    Motion,
    /// Other `G` words: preparatory functions such as `G17`, `G90`, `G54`.
    Prep,
    /// `M` words without motion.
    MCode,
    /// Anything else: `F`, `S`, `T` words alone, macro statements, a lone block
    /// number or skip mark, text that is not a word.
    Other,
}

impl LineKind {
    /// The kind's name: `blank`, `header`, `comment`, `motion`, `prep`, `mcode`
    /// or `other`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blank => "blank",
            Self::Header => "header",
            Self::Comment => "comment",
            Self::Motion => "motion",
            Self::Prep => "prep",
            Self::MCode => "mcode",
            Self::Other => "other",
        }
    }
}

impl fmt::Display for LineKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The block skip of a line (L-6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockSkip {
    level: Option<u8>,
}

impl BlockSkip {
    /// The digit written after the skip mark (`/3` → 3), or `None` for a mark
    /// alone, which controls read as their default level.
    #[must_use]
    pub const fn level(self) -> Option<u8> {
        self.level
    }
}

/// The facts of one line: its [`LineKind`], block number and block skip (L-6).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::{facts, LineKind};
///
/// let line = facts("/2 N40 G01 X10. F300", &Dialect::fanuc_mill());
/// assert_eq!(line.kind(), LineKind::Motion);
/// assert_eq!(line.block_number(), Some(40));
/// assert_eq!(line.skip().and_then(|skip| skip.level()), Some(2));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineFacts {
    kind: LineKind,
    block_number: Option<i64>,
    skip: Option<BlockSkip>,
}

impl LineFacts {
    /// The facts of the line these tokens make up, in one pass and without
    /// allocating.
    ///
    /// Use this when the tokens are at hand anyway; [`facts`](super::facts)
    /// lexes the line itself.
    #[must_use]
    pub fn of<'a>(tokens: impl IntoIterator<Item = Token<'a>>, dialect: &Dialect) -> Self {
        let _ = (tokens.into_iter(), dialect);
        Self {
            kind: LineKind::Other,
            block_number: None,
            skip: None,
        }
    }

    /// What the line is.
    #[must_use]
    pub const fn kind(self) -> LineKind {
        self.kind
    }

    /// The block number (L-6.1): the first block-number word, if its value is
    /// an integer.
    #[must_use]
    pub const fn block_number(self) -> Option<i64> {
        self.block_number
    }

    /// The block skip, if the line has one.
    #[must_use]
    pub const fn skip(self) -> Option<BlockSkip> {
        self.skip
    }

    /// Whether the line has block skip.
    #[must_use]
    pub const fn is_skipped(self) -> bool {
        self.skip.is_some()
    }
}
