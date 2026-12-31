//! Facts about a whole line: kind, block number and block skip (lexical
//! specification, section 6).

use core::fmt;

use super::{Token, TokenKind, Value};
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
    /// A move: an axis word, or a `G` word whose code has the effect `rapid`,
    /// `linear`, `arc-cw` or `arc-ccw` in the dialect (`G0` to `G3` in the
    /// built-in dialects).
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

    /// Whether the words of a line of this kind change the modal state: not
    /// those of a blank, comment or header line (M-2.4). The state, the rules
    /// of lint and the tool loads all ask here, so that they read the same
    /// lines.
    pub(crate) const fn changes_state(self) -> bool {
        match self {
            Self::Blank | Self::Header | Self::Comment => false,
            Self::Motion | Self::Prep | Self::MCode | Self::Other => true,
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
        let block_address = dialect.block_address();
        let mut seen = Seen::default();
        let mut block_number = None;
        let mut skip = None;
        for token in tokens {
            let kind = token.kind();
            match kind {
                TokenKind::Word { address, value } if address == block_address => {
                    if !seen.block_word {
                        seen.block_word = true;
                        block_number = integer(value);
                    }
                }
                TokenKind::Skip if skip.is_none() => {
                    skip = Some(BlockSkip {
                        level: skip_level(token.text()),
                    });
                }
                _ => {}
            }
            seen.see(kind, block_address, dialect);
        }
        Self {
            kind: seen.kind(),
            block_number,
            skip,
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

/// The kind of the line whose tokens have these kinds (L-6.3), in one pass.
pub(crate) fn line_kind<'a>(
    kinds: impl IntoIterator<Item = TokenKind<'a>>,
    dialect: &Dialect,
) -> LineKind {
    let block_address = dialect.block_address();
    let mut seen = Seen::default();
    for kind in kinds {
        seen.see(kind, block_address, dialect);
    }
    seen.kind()
}

/// What one pass over a line's tokens has seen (L-6.3).
#[derive(Clone, Copy)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one flag per condition of the kind table"
)]
struct Seen {
    /// A token other than `Space`.
    anything: bool,
    /// A block-number word.
    block_word: bool,
    /// A word other than a block-number word.
    word: bool,
    /// Every such word has address `O`.
    only_o: bool,
    /// An axis word, or `G0` to `G3`.
    motion: bool,
    /// A `G` word.
    g: bool,
    /// An `M` word.
    m: bool,
    /// A `Comment`.
    comment: bool,
    /// A `Delimiter`.
    delimiter: bool,
    /// An `Other` or `Macro` token.
    other: bool,
}

impl Default for Seen {
    fn default() -> Self {
        Self {
            anything: false,
            block_word: false,
            word: false,
            only_o: true,
            motion: false,
            g: false,
            m: false,
            comment: false,
            delimiter: false,
            other: false,
        }
    }
}

impl Seen {
    /// Notes one token of the line.
    #[inline]
    fn see(&mut self, kind: TokenKind<'_>, block_address: char, dialect: &Dialect) {
        match kind {
            TokenKind::Space => return,
            TokenKind::Word { address, .. } if address == block_address => {}
            TokenKind::Word { address, value } => {
                self.word = true;
                self.only_o &= address == 'O';
                if dialect.is_axis_word(address) {
                    self.motion = true;
                } else if address == 'G' {
                    self.g = true;
                    // A code's meaning comes from the dialect (L-6.3).
                    self.motion = self.motion
                        || matches!(value, Value::Number(code) if dialect.is_motion_code(code));
                } else if address == 'M' {
                    self.m = true;
                }
            }
            TokenKind::Comment => self.comment = true,
            TokenKind::Skip => {}
            TokenKind::Delimiter => self.delimiter = true,
            _ => self.other = true,
        }
        self.anything = true;
    }

    /// The kind table of L-6.3: the first row that matches.
    const fn kind(self) -> LineKind {
        if !self.anything {
            LineKind::Blank
        } else if self.delimiter {
            LineKind::Header
        } else if !self.word {
            if self.comment && !self.other {
                LineKind::Comment
            } else {
                LineKind::Other
            }
        } else if self.only_o {
            LineKind::Header
        } else if self.motion {
            LineKind::Motion
        } else if self.g {
            LineKind::Prep
        } else if self.m {
            LineKind::MCode
        } else {
            LineKind::Other
        }
    }
}

/// The value of a word if it is a number with an integer value.
fn integer(value: Value<'_>) -> Option<i64> {
    match value {
        Value::Number(number) => number.to_i64(),
        _ => None,
    }
}

/// The digit after the skip mark of a `Skip` token's text (L-4.4).
fn skip_level(text: &str) -> Option<u8> {
    text.as_bytes()
        .get(1)
        .filter(|b| b.is_ascii_digit())
        .map(|b| b - b'0')
}
