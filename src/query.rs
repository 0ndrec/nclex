//! Finding text, words, codes, tool changes and loads, motion modes, blocks and
//! the starts of programs in the lines of a [`Program`](crate::program::Program).
//!
//! Queries read lines lazily, in order, and allocate nothing per line or per
//! match; the [`ProgramIndex`] keeps one entry per program start. The behaviour is defined by the [query specification].
//!
//! [query specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/query.md

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::iter::FusedIterator;
use core::ops::Range;

use crate::dialect::WordRole;
use crate::lex::{LineKind, TokenKind, Value};
use crate::modal::Effect;
use crate::number::Decimal;
use crate::program::{Line, LineTokens, Lines};

/// What to look for: text, a word or a G/M code.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::Query;
///
/// let program = Program::new("N10 G0 X0\nN20 G1 X10 F300\nN30 G1 X20 F300.0", Dialect::fanuc_mill())?;
/// let query = Query::word('F').value("300".parse()?);
/// let blocks: Vec<_> = query.find(program.lines()).map(|m| m.block_number()).collect();
/// assert_eq!(blocks, [Some(20), Some(30)]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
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
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("G0 X1 (DRILL)\nM98 P1000 (call drill)", Dialect::fanuc_mill())?;
    /// let lines: Vec<_> = Query::text("drill").find(program.lines()).map(|m| m.line().index()).collect();
    /// // Occurrences inside comments are skipped by default.
    /// assert!(lines.is_empty());
    /// let found = Query::text("drill").in_comments(true).find(program.lines()).count();
    /// assert_eq!(found, 2);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn text(literal: impl Into<String>) -> Self {
        Self {
            pattern: Pattern::Text(literal.into().into_boxed_str()),
            case_sensitive: false,
            in_comments: false,
        }
    }

    /// Words with `address`, in either case (S-2.4).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("T1 M6\nG0 X1\nT2 M6", Dialect::fanuc_mill())?;
    /// let tools: Vec<_> = Query::word('t').find(program.lines()).map(|m| m.text()).collect();
    /// assert_eq!(tools, ["T1", "T2"]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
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
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("G1 X1\nG01 X2\nG1.0 X3\nG10 L2", Dialect::fanuc_mill())?;
    /// assert_eq!(Query::code("G01")?.find(program.lines()).count(), 3);
    /// assert!(Query::code("X1").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn code(code: &str) -> Result<Self, QueryError> {
        let bad = QueryError {
            kind: QueryErrorKind::BadCode,
        };
        let mut chars = code.chars();
        let Some(address @ ('G' | 'g' | 'M' | 'm')) = chars.next() else {
            return Err(bad);
        };
        let number = chars.as_str();
        let (integer, fraction) = number.split_once('.').unwrap_or((number, "1"));
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(integer) || !digits(fraction) {
            return Err(bad);
        }
        let value: Decimal = number.parse().map_err(|_| bad.clone())?;
        Ok(Self::word(address).value(value))
    }

    /// Whether text matches letters in their case only (S-2.2).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("(Roughing)\n(ROUGHING)", Dialect::fanuc_mill())?;
    /// let exact = Query::text("ROUGH").in_comments(true).case_sensitive(true);
    /// assert_eq!(exact.find(program.lines()).count(), 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn case_sensitive(mut self, yes: bool) -> Self {
        self.case_sensitive = yes;
        self
    }

    /// Whether text inside comments counts (S-2.3).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("G0 X1 (TOOL 5)\nT5 M6", Dialect::fanuc_mill())?;
    /// assert_eq!(Query::text("5").find(program.lines()).count(), 1);
    /// assert_eq!(Query::text("5").in_comments(true).find(program.lines()).count(), 2);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn in_comments(mut self, yes: bool) -> Self {
        self.in_comments = yes;
        self
    }

    /// Also matches words of this value (S-2.4); text queries ignore it.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("M3\nM8\nM9\nM5", Dialect::fanuc_mill())?;
    /// let coolant = Query::word('M').value("8".parse()?).value("9".parse()?);
    /// assert_eq!(coolant.find(program.lines()).count(), 2);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn value(mut self, value: Decimal) -> Self {
        if let Pattern::Word { values, .. } = &mut self.pattern {
            values.push(value);
        }
        self
    }

    /// Matches words of at least this value (S-2.4); text queries ignore it.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("S500 M3\nS12000 M3", Dialect::fanuc_mill())?;
    /// let fast = Query::word('S').min("10000".parse()?);
    /// let lines: Vec<_> = fast.find(program.lines()).map(|m| m.line().index()).collect();
    /// assert_eq!(lines, [1]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn min(mut self, value: Decimal) -> Self {
        if let Pattern::Word { min, .. } = &mut self.pattern {
            *min = Some(value);
        }
        self
    }

    /// Matches words of at most this value (S-2.4); text queries ignore it.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("G1 Z-1 F100\nG1 Z-30 F100", Dialect::fanuc_mill())?;
    /// let deep = Query::word('Z').max("-10".parse()?);
    /// assert_eq!(deep.find(program.lines()).count(), 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn max(mut self, value: Decimal) -> Self {
        if let Pattern::Word { max, .. } = &mut self.pattern {
            *max = Some(value);
        }
        self
    }

    /// The matches in `lines`, in order (S-2.6).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("G0 X1\nG1 X2\nG0 X3\nG1 X4", Dialect::fanuc_mill())?;
    /// // Only lines 2 and 3.
    /// let rapid = Query::code("G0")?;
    /// let lines: Vec<_> = rapid.find(program.lines_in(2..4)).map(|m| m.line().index()).collect();
    /// assert_eq!(lines, [2]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn find<'p, 'q>(&'q self, mut lines: Lines<'p>) -> Matches<'p, 'q> {
        if matches!(&self.pattern, Pattern::Text(literal) if literal.is_empty()) {
            lines.finish();
        }
        Matches {
            query: self,
            lines,
            cursor: None,
        }
    }

    /// A byte every matching line holds, and whether it compares exactly or
    /// in either ASCII case.
    fn lead(&self) -> Option<(u8, bool)> {
        match &self.pattern {
            Pattern::Text(literal) => literal
                .as_bytes()
                .first()
                .map(|&byte| (byte, self.case_sensitive)),
            Pattern::Word { address, .. } => ascii(*address).map(|byte| (byte, false)),
        }
    }

    /// Where the matches in `line` start, or `None` when it has none for sure
    /// (S-4.1). The line holds the query's lead byte.
    fn start<'p>(&self, line: Line<'p>) -> Option<Cursor<'p>> {
        let at = match &self.pattern {
            Pattern::Text(literal) => {
                let at = find(line.content(), 0, literal, self.case_sensitive)?;
                if line.is_blank() {
                    return None;
                }
                at
            }
            Pattern::Word { address, .. } => {
                let letter = ascii(*address)?;
                position(line.content().as_bytes(), letter, false)?;
                0
            }
        };
        Some(Cursor {
            line,
            at,
            tokens: line.tokens(),
            token_end: 0,
            in_comment: false,
        })
    }

    /// The next match at or after the cursor, if any.
    fn next_in<'p>(&self, cursor: &mut Cursor<'p>) -> Option<Match<'p>> {
        let content = cursor.line.content();
        match &self.pattern {
            Pattern::Text(literal) => loop {
                let start = find(content, cursor.at, literal, self.case_sensitive)?;
                let end = start + literal.len();
                cursor.at = end;
                if !self.in_comments && cursor.inside_comment(start, end) {
                    continue;
                }
                return Some(Match {
                    line: cursor.line,
                    span: start..end,
                    text: content.get(start..end).unwrap_or_default(),
                });
            },
            Pattern::Word {
                address,
                values,
                min,
                max,
            } => {
                let unconditional = values.is_empty() && min.is_none() && max.is_none();
                let accepts = |value: Value<'_>| {
                    if unconditional {
                        return true;
                    }
                    let Value::Number(value) = value else {
                        return false;
                    };
                    (values.is_empty() || values.contains(&value))
                        && min.is_none_or(|min| value >= min)
                        && max.is_none_or(|max| value <= max)
                };
                let letter = u8::try_from(*address).ok()?;
                while let Some(token) = cursor.tokens.next_word(letter) {
                    if let TokenKind::Word { value, .. } = token.kind() {
                        if accepts(value) {
                            return Some(Match {
                                line: cursor.line,
                                span: token.span(),
                                text: token.text(),
                            });
                        }
                    }
                }
                None
            }
        }
    }
}

/// The search state in one line.
#[derive(Debug, Clone)]
struct Cursor<'p> {
    line: Line<'p>,
    /// Where a text search resumes in the line's content.
    at: usize,
    /// The tokens not yet read.
    tokens: LineTokens<'p>,
    /// The end of the token last read, for the comment check.
    token_end: usize,
    /// Whether the token last read is a comment.
    in_comment: bool,
}

impl Cursor<'_> {
    /// Whether `start..end` lies wholly inside a comment token (S-2.3). Calls
    /// come in order of position, so the tokens are read once.
    fn inside_comment(&mut self, start: usize, end: usize) -> bool {
        while self.token_end <= start {
            let Some((end, comment)) = self.tokens.next_comment_extent() else {
                return false;
            };
            self.token_end = end;
            self.in_comment = comment;
        }
        self.in_comment && end <= self.token_end
    }
}

/// Whether two bytes are equal, or equal ignoring ASCII case.
#[inline]
fn same(a: u8, b: u8, exact: bool) -> bool {
    if exact {
        a == b
    } else {
        a.eq_ignore_ascii_case(&b)
    }
}

/// The first byte of `hay` equal to `byte`, or equal ignoring ASCII case
/// unless `exact`. Eight bytes at a time: a letter's two cases differ only in
/// bit `0x20`, so setting that bit in every byte makes one comparison find
/// both.
#[inline]
fn position(hay: &[u8], byte: u8, exact: bool) -> Option<usize> {
    const ONES: u64 = u64::from_ne_bytes([0x01; 8]);
    const HIGHS: u64 = u64::from_ne_bytes([0x80; 8]);
    let mask = if !exact && byte.is_ascii_alphabetic() {
        0x20
    } else {
        0
    };
    let target = byte | mask;
    let (masks, targets) = (
        u64::from_ne_bytes([mask; 8]),
        u64::from_ne_bytes([target; 8]),
    );
    let mut chunks = hay.chunks_exact(8);
    let mut offset = 0;
    for chunk in chunks.by_ref() {
        let word = u64::from_ne_bytes(<[u8; 8]>::try_from(chunk).unwrap_or_default());
        let diff = (word | masks) ^ targets;
        // Whether a byte of `diff` is zero.
        if diff.wrapping_sub(ONES) & !diff & HIGHS != 0 {
            if let Some(at) = chunk.iter().position(|&b| b | mask == target) {
                return Some(offset + at);
            }
        }
        offset += 8;
    }
    chunks
        .remainder()
        .iter()
        .position(|&b| b | mask == target)
        .map(|at| offset + at)
}

/// The first occurrence of `needle` in `haystack` at or after `from`. Matching
/// bytes of a valid UTF-8 needle only ever start and end on character
/// boundaries, since non-ASCII bytes compare exactly.
#[inline]
fn find(haystack: &str, from: usize, needle: &str, exact: bool) -> Option<usize> {
    let hay = haystack.as_bytes().get(from..)?;
    let (&first, rest) = needle.as_bytes().split_first()?;
    let mut next = 0;
    while let Some(candidate) = hay.get(next..) {
        let at = next + position(candidate, first, exact)?;
        let tail = hay.get(at + 1..at + 1 + rest.len())?;
        if tail.iter().zip(rest).all(|(&a, &b)| same(a, b, exact)) {
            return Some(from + at);
        }
        next = at + 1;
    }
    None
}

/// The byte of an ASCII address letter; words have no other addresses.
#[inline]
fn ascii(address: char) -> Option<u8> {
    u8::try_from(address).ok().filter(u8::is_ascii)
}

/// Skips the lines of `lines` before the first one that holds `byte` (S-4.1),
/// scanning the text of all of them at once rather than line by line; false,
/// with nothing left, when none does. Called after a line without a match, so
/// that a run of such lines costs one scan.
#[inline]
fn skip_ahead(lines: &mut Lines<'_>, byte: u8, exact: bool) -> bool {
    let (text, start) = lines.rest();
    if let Some(at) = position(text, byte, exact) {
        lines.skip_to(start + at);
        true
    } else {
        lines.finish();
        false
    }
}

/// The next line of `lines` that holds `byte`: the next line itself when it
/// does, else the first found by [`skip_ahead`].
#[inline]
fn next_with_byte<'p>(lines: &mut Lines<'p>, byte: u8, exact: bool) -> Option<Line<'p>> {
    let line = lines.next()?;
    if position(line.content().as_bytes(), byte, exact).is_some() {
        return Some(line);
    }
    if !skip_ahead(lines, byte, exact) {
        return None;
    }
    lines.next()
}

/// The value of a word as an integer, if it is one.
fn integer(value: Value<'_>) -> Option<i64> {
    match value {
        Value::Number(number) => number.to_i64(),
        _ => None,
    }
}

/// The value of the first word with `address` in `line`, if it has one.
fn first_word(line: Line<'_>, address: u8) -> Option<Value<'_>> {
    match line.tokens().next_word(address)?.kind() {
        TokenKind::Word { value, .. } => Some(value),
        _ => None,
    }
}

/// An iterator over the matches of a [`Query`].
///
/// Created by [`Query::find`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::Query;
///
/// let program = Program::new("X1 X2\nX3", Dialect::fanuc_mill())?;
/// let query = Query::word('X');
/// let mut matches = query.find(program.lines());
/// assert_eq!(matches.next().map(|m| m.text()), Some("X1"));
/// assert_eq!(matches.next().map(|m| m.text()), Some("X2"));
/// assert_eq!(matches.next().map(|m| m.line().index()), Some(1));
/// assert!(matches.next().is_none());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct Matches<'p, 'q> {
    query: &'q Query,
    lines: Lines<'p>,
    /// The line being searched.
    cursor: Option<Cursor<'p>>,
}

impl<'p> Iterator for Matches<'p, '_> {
    type Item = Match<'p>;

    fn next(&mut self) -> Option<Match<'p>> {
        let query = self.query;
        loop {
            if let Some(found) = self.cursor.as_mut().and_then(|c| query.next_in(c)) {
                return Some(found);
            }
            let line = self.lines.next()?;
            self.cursor = query.start(line);
            if self.cursor.is_none() {
                if let Some((byte, exact)) = query.lead() {
                    if !skip_ahead(&mut self.lines, byte, exact) {
                        return None;
                    }
                }
            }
        }
    }
}

impl FusedIterator for Matches<'_, '_> {}

/// One match of a [`Query`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::Query;
///
/// let program = Program::new("N40 G1 X5 F200", Dialect::fanuc_mill())?;
/// let m = Query::word('F').find(program.lines()).next().unwrap();
/// assert_eq!((m.text(), m.span(), m.block_number()), ("F200", 10..14, Some(40)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct Match<'p> {
    line: Line<'p>,
    span: Range<usize>,
    text: &'p str,
}

impl<'p> Match<'p> {
    /// The line of the match.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("G0 X1\nG1 X2 F100", Dialect::fanuc_mill())?;
    /// let m = Query::word('F').find(program.lines()).next().unwrap();
    /// assert_eq!((m.line().index(), m.line().content()), (1, "G1 X2 F100"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn line(&self) -> Line<'p> {
        self.line
    }

    /// Where the match is in the line's content, in bytes.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("G1 X2 F100", Dialect::fanuc_mill())?;
    /// let m = Query::text("x2").find(program.lines()).next().unwrap();
    /// assert_eq!(&m.line().content()[m.span()], "X2");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// Where the match is in the source, in bytes (P-6.5).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("G0 X1\nG1 X2 F100", Dialect::fanuc_mill())?;
    /// let m = Query::word('F').find(program.lines()).next().unwrap();
    /// assert_eq!((m.span(), m.source_span()), (6..10, 12..16));
    /// assert_eq!(&program.source()[m.source_span()], "F100");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn source_span(&self) -> Range<usize> {
        self.line.source_span(self.span())
    }

    /// The matched text.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("G1 X2 F100", Dialect::fanuc_mill())?;
    /// // The text as written, whatever the case of the query.
    /// let m = Query::text("x2").find(program.lines()).next().unwrap();
    /// assert_eq!(m.text(), "X2");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn text(&self) -> &'p str {
        self.text
    }

    /// The block number of the match's line (L-6.1).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::Query;
    ///
    /// let program = Program::new("N10 G0 X1\nG1 X2 F100", Dialect::fanuc_mill())?;
    /// let blocks: Vec<_> = Query::word('X').find(program.lines()).map(|m| m.block_number()).collect();
    /// assert_eq!(blocks, [Some(10), None]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn block_number(&self) -> Option<i64> {
        self.line.facts().block_number()
    }
}

/// A line that changes the tool, and the tool it selects.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::tool_changes;
///
/// let program = Program::new("T1 M6\nG0 X1\nT2 M6", Dialect::fanuc_mill())?;
/// let change = tool_changes(program.lines(), 'T').nth(1).unwrap();
/// assert_eq!((change.line().index(), change.tool()), (2, Some(2)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ToolChange<'p> {
    line: Line<'p>,
    tool: Option<i64>,
}

impl<'p> ToolChange<'p> {
    /// The line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::tool_changes;
    ///
    /// let program = Program::new("G0 X1\nT5 M6", Dialect::fanuc_mill())?;
    /// let change = tool_changes(program.lines(), 'T').next().unwrap();
    /// assert_eq!(change.line().content(), "T5 M6");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn line(&self) -> Line<'p> {
        self.line
    }

    /// The tool, or `None` when the word's value is not an integer. With
    /// the dialect's tool offset digits (D-1.8), the value without them, or
    /// `None` for a negative value.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::tool_changes;
    ///
    /// let program = Program::new("T5 M6\nT#1 M6", Dialect::fanuc_mill())?;
    /// let tools: Vec<_> = tool_changes(program.lines(), 'T').map(|c| c.tool()).collect();
    /// assert_eq!(tools, [Some(5), None]);
    ///
    /// let lathe = Dialect::fanuc_turn().with_tool_offset_digits(2)?;
    /// let program = Program::new("T0101\nT0102\nT0202", lathe)?;
    /// let tools: Vec<_> = tool_changes(program.lines(), 'T').map(|c| c.tool()).collect();
    /// assert_eq!(tools, [Some(1), Some(2)]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn tool(&self) -> Option<i64> {
        self.tool
    }
}

/// The lines in `lines` that change the tool, the tool being the first word
/// with `address` on a line (S-3.1).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::tool_changes;
///
/// let program = Program::new("T1 M6\nT1\nT2 M6\nT2", Dialect::fanuc_mill())?;
/// // A line that selects the tool already selected is not a change.
/// let lines: Vec<_> = tool_changes(program.lines(), 'T').map(|c| c.line().index()).collect();
/// assert_eq!(lines, [0, 2]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn tool_changes(lines: Lines<'_>, address: char) -> ToolChanges<'_> {
    ToolChanges {
        lines,
        address: address.to_ascii_uppercase(),
        last: None,
    }
}

/// An iterator over tool changes.
///
/// Created by [`tool_changes`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::tool_changes;
///
/// let program = Program::new("T1 M6\nT2 M6\nT3 M6", Dialect::fanuc_mill())?;
/// assert_eq!(tool_changes(program.lines(), 'T').count(), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct ToolChanges<'p> {
    lines: Lines<'p>,
    address: char,
    /// The tool of the last change; `None` before the first one, so that it
    /// is a change whatever its tool.
    last: Option<i64>,
}

impl<'p> Iterator for ToolChanges<'p> {
    type Item = ToolChange<'p>;

    fn next(&mut self) -> Option<ToolChange<'p>> {
        // Words have ASCII addresses only.
        let address = ascii(self.address)?;
        while let Some(line) = next_with_byte(&mut self.lines, address, false) {
            let Some(value) = first_word(line, address) else {
                continue;
            };
            let tool = integer(value);
            // The value without its offset digits (S-3.1).
            let tool = match line.dialect().tool_offset_digits() {
                Some(digits) => tool
                    .filter(|&tool| tool >= 0)
                    .map(|tool| tool / 10_i64.pow(u32::from(digits))),
                None => tool,
            };
            if tool.is_some() && tool == self.last {
                continue;
            }
            self.last = tool;
            return Some(ToolChange { line, tool });
        }
        None
    }
}

impl FusedIterator for ToolChanges<'_> {}

/// A line where a tool is loaded, and the tool (S-3.5).
/// Yielded by [`tool_loads`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::tool_loads;
/// let program = Program::new("T1 M6\nG0 X1 T2\nM6", Dialect::fanuc_mill())?;
/// let load = tool_loads(program.lines()).nth(1).unwrap();
/// assert_eq!((load.line().index(), load.tool()), (2, Some(2)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ToolLoad<'p> {
    line: Line<'p>,
    tool: Option<i64>,
}

impl<'p> ToolLoad<'p> {
    /// The line.
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::tool_loads;
    /// let program = Program::new("T5\nG0 X1\nM6", Dialect::fanuc_mill())?;
    /// let load = tool_loads(program.lines()).next().unwrap();
    /// assert_eq!(load.line().content(), "M6");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn line(&self) -> Line<'p> {
        self.line
    }

    /// The tool, as the state gives it after the line (M-2.5): the value of
    /// the last tool word up to the line when it is an integer, without the
    /// dialect's tool offset digits (D-1.8); `None` otherwise, and before
    /// any tool word.
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::tool_loads;
    /// let program = Program::new("M6\nT#1 M6\nT7 M6", Dialect::fanuc_mill())?;
    /// let tools: Vec<_> = tool_loads(program.lines()).map(|l| l.tool()).collect();
    /// assert_eq!(tools, [None, None, Some(7)]);
    /// let lathe = Dialect::fanuc_turn().with_tool_offset_digits(2)?;
    /// let program = Program::new("T0101\nT0102\nT0202", lathe)?;
    /// let tools: Vec<_> = tool_loads(program.lines()).map(|l| l.tool()).collect();
    /// assert_eq!(tools, [Some(1), Some(2)]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn tool(&self) -> Option<i64> {
        self.tool
    }
}

/// The lines in `lines` where a tool is loaded, into the spindle or to the
/// cutting position of a turret (S-3.5): a line with a code of the effect
/// `tool-change` (`M6` in the built-in mill dialects), or, in a dialect
/// without such a code, a line with a tool word. A line that loads the tool
/// of the last load is not one.
///
/// Unlike [`tool_changes`], a tool word alone only selects the next tool:
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::{tool_changes, tool_loads};
/// let program = Program::new("T1 M6\nG0 X0 T2\nG1 X5\nM6\nM6", Dialect::fanuc_mill())?;
/// let loads: Vec<_> = tool_loads(program.lines()).map(|l| l.line().index()).collect();
/// assert_eq!(loads, [0, 3]);
/// let changes: Vec<_> = tool_changes(program.lines(), 'T').map(|c| c.line().index()).collect();
/// assert_eq!(changes, [0, 1]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn tool_loads(lines: Lines<'_>) -> ToolLoads<'_> {
    let dialect = lines.dialect();
    let (mut g, mut m) = (false, false);
    for (address, _, code) in dialect.codes() {
        if code.effects().contains(Effect::ToolChange) {
            g |= address == 'G';
            m |= address == 'M';
        }
    }
    ToolLoads {
        lines,
        tool: dialect.address(WordRole::Tool).and_then(ascii),
        g,
        m,
        divisor: dialect
            .tool_offset_digits()
            .map(|digits| 10_i64.pow(u32::from(digits))),
        selected: None,
        last: None,
    }
}

/// An iterator over tool loads.
/// Created by [`tool_loads`].
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::tool_loads;
/// let program = Program::new("T1 M6\nT2 M6\nT3 M6", Dialect::fanuc_mill())?;
/// assert_eq!(tool_loads(program.lines()).count(), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct ToolLoads<'p> {
    lines: Lines<'p>,
    /// The tool address, if the dialect has one.
    tool: Option<u8>,
    /// Whether a `G` code, an `M` code, has the effect `tool-change`; when
    /// neither does, the tool word loads (S-3.5).
    g: bool,
    m: bool,
    /// 10 to the power of the dialect's tool offset digits, if it has them.
    divisor: Option<i64>,
    /// The tool of the last tool word read, as the state keeps it.
    selected: Option<i64>,
    /// The tool of the last load; `None` before the first one, so that it
    /// is a load whatever its tool.
    last: Option<i64>,
}

impl<'p> Iterator for ToolLoads<'p> {
    type Item = ToolLoad<'p>;

    fn next(&mut self) -> Option<ToolLoad<'p>> {
        let by_code = self.g || self.m;
        for line in self.lines.by_ref() {
            // Only a line with the tool address or the address of a
            // `tool-change` code is read (S-4.1).
            let content = line.content().as_bytes();
            let holds = |byte: u8| position(content, byte, false).is_some();
            if !(self.tool.is_some_and(holds) || (self.g && holds(b'G')) || (self.m && holds(b'M')))
            {
                continue;
            }
            // The state reads no word of these lines (M-2.5).
            if matches!(
                line.kind(),
                LineKind::Blank | LineKind::Comment | LineKind::Header
            ) {
                continue;
            }
            let (mut changes, mut has_tool) = (false, false);
            let mut tokens = line.tokens();
            // In the order of the state: codes before the tool word.
            while let Some((address, value)) = tokens.next_word_value() {
                let Some(address) = ascii(address) else {
                    continue;
                };
                if (address == b'G' && self.g) || (address == b'M' && self.m) {
                    changes |= integer(value)
                        .and_then(|code| u16::try_from(code).ok())
                        .is_some_and(|code| {
                            line.dialect()
                                .effects(char::from(address), code)
                                .contains(Effect::ToolChange)
                        });
                } else if Some(address) == self.tool {
                    has_tool = true;
                    let tool = integer(value);
                    self.selected = match self.divisor {
                        Some(divisor) => tool.filter(|&tool| tool >= 0).map(|tool| tool / divisor),
                        None => tool,
                    };
                }
            }
            let loads = if by_code { changes } else { has_tool };
            if loads && (self.selected.is_none() || self.selected != self.last) {
                self.last = self.selected;
                return Some(ToolLoad {
                    line,
                    tool: self.selected,
                });
            }
        }
        None
    }
}

impl FusedIterator for ToolLoads<'_> {}

/// The lines in `lines` with a `G` word whose code has the effect `rapid`,
/// `linear`, `arc-cw` or `arc-ccw` in the program's dialect (S-3.2): `G0`,
/// `G1`, `G2` or `G3` in the built-in dialects.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::motion_mode_lines;
///
/// let program = Program::new("G0 X1\nX2\nG01 X3 F100\nG81 Z-5 R1", Dialect::fanuc_mill())?;
/// let lines: Vec<_> = motion_mode_lines(program.lines()).map(|l| l.index()).collect();
/// assert_eq!(lines, [0, 2]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn motion_mode_lines(lines: Lines<'_>) -> MotionModeLines<'_> {
    MotionModeLines { lines }
}

/// An iterator over the lines that set a motion mode.
///
/// Created by [`motion_mode_lines`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::motion_mode_lines;
///
/// let program = Program::new("G0 X1\nG2 X2 R1", Dialect::fanuc_mill())?;
/// let last = motion_mode_lines(program.lines()).last().unwrap();
/// assert_eq!(last.content(), "G2 X2 R1");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct MotionModeLines<'p> {
    lines: Lines<'p>,
}

impl<'p> Iterator for MotionModeLines<'p> {
    type Item = Line<'p>;

    fn next(&mut self) -> Option<Line<'p>> {
        while let Some(line) = next_with_byte(&mut self.lines, b'G', false) {
            let mut tokens = line.tokens();
            while let Some(token) = tokens.next_word(b'G') {
                if let TokenKind::Word { value, .. } = token.kind() {
                    if integer(value).is_some_and(|code| line.dialect().is_motion_code(code)) {
                        return Some(line);
                    }
                }
            }
        }
        None
    }
}

impl FusedIterator for MotionModeLines<'_> {}

/// The first line in `lines` with block number `number` (S-3.3).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::block;
///
/// let program = Program::new("N10 G0 X1\nN20 G1 X2 F100\nN20 M30", Dialect::fanuc_mill())?;
/// assert_eq!(block(program.lines(), 20).map(|l| l.index()), Some(1));
/// assert!(block(program.lines(), 30).is_none());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn block(mut lines: Lines<'_>, number: i64) -> Option<Line<'_>> {
    lines.find(|line| line.facts().block_number() == Some(number))
}

/// A line that starts a program, and its program number (S-3.4).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::program_index;
///
/// let program = Program::new("O1000 (MAIN)\nM30\n", Dialect::fanuc_mill())?;
/// let index = program_index(program.lines());
/// let start = index.starts()[0];
/// assert_eq!((start.line().content(), start.number()), ("O1000 (MAIN)", 1000));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ProgramStart<'p> {
    line: Line<'p>,
    number: i64,
}

impl<'p> ProgramStart<'p> {
    /// The line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::program_index;
    ///
    /// let program = Program::new("%\nO10\nM30\n%\n", Dialect::fanuc_mill())?;
    /// assert_eq!(program_index(program.lines()).starts()[0].line().index(), 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn line(&self) -> Line<'p> {
        self.line
    }

    /// The program number: the value of the line's first `O` word.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::program_index;
    ///
    /// let program = Program::new("O0010\nM99\n", Dialect::fanuc_mill())?;
    /// assert_eq!(program_index(program.lines()).starts()[0].number(), 10);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn number(&self) -> i64 {
        self.number
    }
}

/// The starts of the programs in some lines, found in one pass, and the line
/// of each program number (S-3.4).
///
/// Created by [`program_index`]. It borrows the program, which therefore
/// cannot change while the index exists.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::program_index;
///
/// let program = Program::new("O1\nM98 P2\nM30\nO2\nG1 X1\nM99\n", Dialect::fanuc_mill())?;
/// let index = program_index(program.lines());
/// assert_eq!(index.starts().len(), 2);
/// assert_eq!(index.get(2).map(|line| line.index()), Some(3));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct ProgramIndex<'p> {
    /// In line order.
    starts: Vec<ProgramStart<'p>>,
    /// Indices into `starts`, by number and then by line.
    by_number: Vec<usize>,
}

impl<'p> ProgramIndex<'p> {
    /// The program starts, in line order.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::program_index;
    ///
    /// let program = Program::new("O20\nM99\nO10\nM99\n", Dialect::fanuc_mill())?;
    /// let index = program_index(program.lines());
    /// let numbers: Vec<_> = index.starts().iter().map(|start| start.number()).collect();
    /// assert_eq!(numbers, [20, 10]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn starts(&self) -> &[ProgramStart<'p>] {
        &self.starts
    }

    /// The line of the first program start with `number`, in O(log n) of the
    /// starts.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::query::program_index;
    ///
    /// let program = Program::new("O1\nG65 P9010 A1\nM30\nO9010\n#100=#1\nM99\n", Dialect::fanuc_mill())?;
    /// let index = program_index(program.lines());
    /// assert_eq!(index.get(9010).map(|line| line.index()), Some(3));
    /// assert!(index.get(9011).is_none());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn get(&self, number: i64) -> Option<Line<'p>> {
        let start = |at: &usize| self.starts.get(*at);
        let first = self
            .by_number
            .partition_point(|at| start(at).is_some_and(|start| start.number < number));
        let found = start(self.by_number.get(first)?)?;
        (found.number == number).then_some(found.line)
    }
}

/// The program starts in `lines`, found in one pass: the lines whose first
/// `O` word has an integer value (S-3.4).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
/// use nclex::query::program_index;
///
/// let program = Program::new("%\nO1000\nM98 P2000\nM30\nO2000\nG0 X1\nM99\n%\n", Dialect::fanuc_mill())?;
/// let index = program_index(program.lines());
/// let lines: Vec<_> = index.starts().iter().map(|start| start.line().index()).collect();
/// assert_eq!(lines, [1, 4]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn program_index(mut lines: Lines<'_>) -> ProgramIndex<'_> {
    let mut starts = Vec::new();
    while let Some(line) = next_with_byte(&mut lines, b'O', false) {
        if let Some(number) = first_word(line, b'O').and_then(integer) {
            starts.push(ProgramStart { line, number });
        }
    }
    let mut by_number: Vec<usize> = (0..starts.len()).collect();
    // Stable: starts with the same number stay in line order.
    by_number.sort_by_key(|&at| starts.get(at).map(|start| start.number));
    ProgramIndex { starts, by_number }
}

/// Why a query could not be made.
///
/// ```
/// use nclex::query::Query;
///
/// let error = Query::code("T1").unwrap_err();
/// assert!(error.to_string().starts_with("bad-code: expected G or M and a number"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryError {
    kind: QueryErrorKind,
}

impl QueryError {
    /// What was wrong.
    ///
    /// ```
    /// use nclex::query::{Query, QueryErrorKind};
    ///
    /// assert_eq!(Query::code("G").unwrap_err().kind(), QueryErrorKind::BadCode);
    /// ```
    #[must_use]
    pub const fn kind(&self) -> QueryErrorKind {
        self.kind
    }
}

/// The kind of a [`QueryError`].
///
/// ```
/// use nclex::query::{Query, QueryErrorKind};
///
/// // More digits than a decimal holds.
/// let error = Query::code("G1234567890123456789").unwrap_err();
/// assert_eq!(error.kind(), QueryErrorKind::BadCode);
/// ```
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
