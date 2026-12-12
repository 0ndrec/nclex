//! Whole programs in one buffer.
//!
//! A [`Program`] owns a program's source, splits it into lines and lexes every
//! line once, keeping the results in two compact columns rather than in an
//! object per line or per token. [`Line`] handles and the [`Token`]s they yield
//! borrow the program. The behaviour is defined by the [program store
//! specification].
//!
//! # Layout
//!
//! Offsets are `u32`. Each line costs 8 bytes: where it starts and where its
//! tokens start in the token column. The token column is made of 8-byte slots:
//! each token has one, holding where it starts and a packed word of kind,
//! address, diagnostic and scale; a word has a second slot right after it for its
//! 64-bit value (the mantissa of a number, or the length of an expression's
//! text). Spaces, comments and the other tokens without a value cost 8 bytes, and
//! reading a word finds its value next to it.
//!
//! A token's start is relative to its line, and its end is the next token's
//! start or the end of the line's content, so it is not stored; a line's
//! terminator is read back from the source.
//!
//! # Edits
//!
//! An edit relexes the lines it touches and stops as soon as the line splitting
//! meets an old line start past the inserted text: from there on, lines are
//! split and lexed as before. Because token starts are relative, the slots of the
//! lines after the edit move as they are, and only the line column after it is
//! adjusted.
//!
//! A word is at least two bytes long and every other token at least one, so the
//! token column never has more slots than the source has bytes, and its indices
//! fit in `u32` like the offsets.
//!
//! [program store specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/program.md

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::iter::FusedIterator;
use core::ops::Range;
use core::sync::atomic::{AtomicU64, Ordering};

use crate::dialect::Dialect;
use crate::lex::{DiagnosticCode, LineFacts, Token, TokenKind, Value, tokens};
#[cfg(feature = "sim")]
use crate::lex::{LineKind, line_kind};
use crate::number::Decimal;
use crate::text;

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
    source: String,
    dialect: Dialect,
    /// One entry per line, then one for the end: `lines + 1` entries.
    lines: Vec<LineEntry>,
    /// The tokens of all lines, in order, each word followed by its value.
    slots: Vec<Slot>,
    token_count: usize,
    /// Unique to this source and dialect in the process (M-3.5).
    stamp: u64,
}

impl Program {
    /// Lexes a whole program.
    ///
    /// # Errors
    ///
    /// [`TooLarge`](ProgramErrorKind::TooLarge) if the source is longer than
    /// `u32::MAX` bytes (P-1.3).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    /// use nclex::text::decode;
    ///
    /// // A file's bytes, decoded first.
    /// let bytes = b"%\r\nO1000\r\nG0 X1\r\nM30\r\n%\r\n";
    /// let program = Program::new(decode(bytes).into_text(), Dialect::fanuc_mill())?;
    /// assert_eq!(program.line_count(), 5);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn new(source: impl Into<String>, dialect: Dialect) -> Result<Self, ProgramError> {
        let mut source = source.into();
        let len = offset_limit(source.len())?;
        source.shrink_to_fit();

        // Typical programs have 25–40 bytes per line and one slot per 2–3 bytes;
        // reserving that much avoids most regrowth, and the columns are trimmed
        // at the end. There is never more than one slot per byte.
        let mut lines = Vec::with_capacity(source.len() / 24 + 2);
        let mut slots = Vec::with_capacity(source.len() / 2 + 1);
        let mut token_count = 0;

        for line in text::lines(&source) {
            lines.push(LineEntry {
                start: to_u32(line.start()),
                first: to_u32(slots.len()),
            });
            token_count += lex_line(line.content(), &dialect, &mut slots);
        }
        lines.push(LineEntry {
            start: len,
            first: to_u32(slots.len()),
        });

        lines.shrink_to_fit();
        slots.shrink_to_fit();
        Ok(Self {
            source,
            dialect,
            lines,
            slots,
            token_count,
            stamp: next_stamp(),
        })
    }

    /// The source, exactly as given.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\r\nM30", Dialect::fanuc_mill())?;
    /// assert_eq!(program.source(), "G0 X1\r\nM30");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The dialect the program was lexed with.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1", Dialect::fanuc_mill())?;
    /// assert_eq!(program.dialect().name(), "fanuc-mill");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn dialect(&self) -> &Dialect {
        &self.dialect
    }

    /// The number of lines; at least 1 (P-2.1).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// assert_eq!(Program::new("", Dialect::fanuc_mill())?.line_count(), 1);
    /// assert_eq!(Program::new("G0 X1\nM30\n", Dialect::fanuc_mill())?.line_count(), 2);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.lines.len().saturating_sub(1)
    }

    /// The number of tokens of all lines.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\nM30", Dialect::fanuc_mill())?;
    /// // "G0", " ", "X1" and "M30".
    /// assert_eq!(program.token_count(), 4);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn token_count(&self) -> usize {
        self.token_count
    }

    /// Line `index`, counted from 0.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\nM30", Dialect::fanuc_mill())?;
    /// assert_eq!(program.line(1).map(|l| l.content()), Some("M30"));
    /// assert!(program.line(2).is_none());
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    #[inline]
    pub fn line(&self, index: usize) -> Option<Line<'_>> {
        if index < self.line_count() {
            Some(Line {
                program: self,
                index,
            })
        } else {
            None
        }
    }

    /// The line whose text contains the byte `offset`; the end of the source
    /// belongs to the last line (P-2.3).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\nM30", Dialect::fanuc_mill())?;
    /// assert_eq!(program.line_at(7).map(|l| l.index()), Some(1));
    /// // The end of the source belongs to the last line.
    /// assert_eq!(program.line_at(9).map(|l| l.index()), Some(1));
    /// assert!(program.line_at(10).is_none());
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn line_at(&self, offset: usize) -> Option<Line<'_>> {
        if offset > self.source.len() {
            return None;
        }
        self.line(self.index_at(offset))
    }

    /// The lines, in order.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("N10 G0 X1\nN20 M30", Dialect::fanuc_mill())?;
    /// let blocks: Vec<_> = program.lines().filter_map(|l| l.facts().block_number()).collect();
    /// assert_eq!(blocks, [10, 20]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn lines(&self) -> Lines<'_> {
        Lines {
            program: self,
            front: 0,
            back: self.line_count(),
        }
    }

    /// The lines `range`, clamped to the program (S-1.1).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\nG1 X2\nM30", Dialect::fanuc_mill())?;
    /// let contents: Vec<_> = program.lines_in(1..99).map(|l| l.content()).collect();
    /// assert_eq!(contents, ["G1 X2", "M30"]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn lines_in(&self, range: Range<usize>) -> Lines<'_> {
        let back = range.end.min(self.line_count());
        let front = range.start.min(back);
        Lines {
            program: self,
            front,
            back,
        }
    }

    /// The position of the byte `offset`: its line and its column in `unit`,
    /// as editors count them (P-6.1–P-6.3). There is none past the end of the
    /// source, inside a character, or between the `\r` and the `\n` of a
    /// `\r\n` terminator.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::{ColumnUnit, Position, Program};
    ///
    /// let program = Program::new("(\u{1f600})\r\nG0 X1\n", Dialect::fanuc_mill())?;
    /// // 😀 is four bytes, one character and two UTF-16 units.
    /// assert_eq!(program.position(5, ColumnUnit::Bytes), Some(Position { line: 0, column: 5 }));
    /// assert_eq!(program.position(5, ColumnUnit::Chars), Some(Position { line: 0, column: 2 }));
    /// assert_eq!(program.position(5, ColumnUnit::Utf16), Some(Position { line: 0, column: 3 }));
    /// // Inside 😀, and between `\r` and `\n`.
    /// assert_eq!(program.position(2, ColumnUnit::Utf16), None);
    /// assert_eq!(program.position(7, ColumnUnit::Utf16), None);
    /// // After the final terminator, an editor shows an empty line.
    /// assert_eq!(program.position(14, ColumnUnit::Utf16), Some(Position { line: 2, column: 0 }));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn position(&self, offset: usize, unit: ColumnUnit) -> Option<Position> {
        // False past the end of the source.
        if !self.source.is_char_boundary(offset) {
            return None;
        }
        let line = self.line(self.index_at(offset))?;
        let content = line.content();
        match content.get(..offset - line.start()) {
            Some(before) => Some(Position {
                line: line.index(),
                column: unit.count(before),
            }),
            // Past the content: the end of a source that ends with a terminator,
            // on the line after it, or between `\r` and `\n`.
            None => (offset == self.source.len()).then_some(Position {
                line: line.index() + 1,
                column: 0,
            }),
        }
    }

    /// The offset at `position`, its column counted in `unit`: the inverse of
    /// [`position`](Self::position) (P-6.4). A column past the end of the
    /// line's content is the end of the content. There is none when the line
    /// is past the last line an editor shows, or when the column falls inside
    /// a character.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::{ColumnUnit, Position, Program};
    ///
    /// let program = Program::new("(\u{1f600})\nG0 X1", Dialect::fanuc_mill())?;
    /// let at = |line, column| Position { line, column };
    /// assert_eq!(program.offset(at(0, 3), ColumnUnit::Utf16), Some(5));
    /// // Between the two UTF-16 units of 😀.
    /// assert_eq!(program.offset(at(0, 2), ColumnUnit::Utf16), None);
    /// // Past the end of the line.
    /// assert_eq!(program.offset(at(1, 99), ColumnUnit::Utf16), Some(12));
    /// assert_eq!(program.offset(at(2, 0), ColumnUnit::Utf16), None);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn offset(&self, position: Position, unit: ColumnUnit) -> Option<usize> {
        let Some(line) = self.line(position.line) else {
            // The empty line an editor shows after a final terminator.
            let last = self.line(self.line_count().saturating_sub(1))?;
            return (position.line == self.line_count() && !last.terminator().is_empty())
                .then_some(self.source.len());
        };
        let content = line.content();
        let mut counted = 0;
        for (index, c) in content.char_indices() {
            if counted >= position.column {
                return (counted == position.column).then_some(line.start() + index);
            }
            counted += unit.width(c);
        }
        // At or past the end of the content, or inside its last character.
        (position.column >= counted).then_some(line.start() + content.len())
    }

    /// The token that contains the byte `offset`, with its line (P-6.6). There
    /// is none at the end of a line's content, in a terminator, or past the end
    /// of the source.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\nM30", Dialect::fanuc_mill())?;
    /// let (line, token) = program.token_at(4).unwrap();
    /// assert_eq!((line.index(), token.text()), (0, "X1"));
    /// assert_eq!(line.source_span(token.span()), 3..5);
    /// // The end of the first line's content: no token.
    /// assert!(program.token_at(5).is_none());
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn token_at(&self, offset: usize) -> Option<(Line<'_>, Token<'_>)> {
        let line = self.line_at(offset)?;
        let column = offset - line.start();
        line.tokens()
            .find(|token| token.span().contains(&column))
            .map(|token| (line, token))
    }

    /// Replaces the bytes `range` of the source with `text`, lexing only the
    /// lines that change (P-5.1).
    ///
    /// # Errors
    ///
    /// [`OutOfBounds`](ProgramErrorKind::OutOfBounds) unless
    /// `range.start <= range.end <= source().len()`;
    /// [`NotCharBoundary`](ProgramErrorKind::NotCharBoundary) if an end of the
    /// range splits a character; [`TooLarge`](ProgramErrorKind::TooLarge) if the
    /// result would be longer than `u32::MAX` bytes. The program is then
    /// unchanged.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let mut program = Program::new("G0 X1\nM30\n", Dialect::fanuc_mill())?;
    /// let change = program.replace(3..5, "X25.5")?;
    /// assert_eq!(program.source(), "G0 X25.5\nM30\n");
    /// assert_eq!((change.old_lines(), change.new_lines()), (0..1, 0..1));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn replace(&mut self, range: Range<usize>, text: &str) -> Result<Change, ProgramError> {
        let Range { start, end } = range;
        let len = self.source.len();
        if start > end || end > len {
            return Err(ProgramError {
                kind: ProgramErrorKind::OutOfBounds {
                    start,
                    end,
                    limit: len,
                },
            });
        }
        if let Some(offset) = [start, end]
            .into_iter()
            .find(|&offset| !self.source.is_char_boundary(offset))
        {
            return Err(ProgramError {
                kind: ProgramErrorKind::NotCharBoundary { offset },
            });
        }
        let new_len = (len - (end - start)).checked_add(text.len());
        offset_limit(new_len.unwrap_or(usize::MAX))?;

        // Relexing starts at the line the edit starts in, or at the line before
        // when that one ends with `\r` and a `\n` may arrive right after it.
        let mut first = self.index_at(start);
        if first > 0
            && widen(self.entry(first).start) == start
            && self.source.as_bytes().get(start.wrapping_sub(1)) == Some(&b'\r')
        {
            first -= 1;
        }
        let from = widen(self.entry(first).start);
        let base = widen(self.entry(first).first);
        self.source.replace_range(start..end, text);
        let inserted_end = start + text.len();

        // Lines are split from a line start by what follows alone, so once a
        // new line starts past the inserted text where an old line started,
        // the rest of the program is the old one, shifted.
        let old_count = self.line_count();
        let mut resync = old_count;
        let mut walk = first;
        let mut entries = Vec::new();
        let mut slots = Vec::new();
        let mut added_tokens = 0;
        for line in text::lines(self.source.get(from..).unwrap_or_default()) {
            // Splitting an empty rest gives one empty line, which only an empty
            // source has (L-1).
            if line.text().is_empty() && from > 0 {
                break;
            }
            let at = from + line.start();
            if at >= inserted_end {
                let was = at - inserted_end + end;
                while walk < old_count && widen(self.entry(walk).start) < was {
                    walk += 1;
                }
                if walk < old_count && widen(self.entry(walk).start) == was {
                    resync = walk;
                    break;
                }
            }
            entries.push(LineEntry {
                start: to_u32(at),
                first: to_u32(base + slots.len()),
            });
            added_tokens += lex_line(line.content(), &self.dialect, &mut slots);
        }

        let removed = base..widen(self.entry(resync).first);
        let removed_tokens = LineTokens {
            content: "",
            slots: self.slots.get(removed.clone()).unwrap_or_default(),
        }
        .count();
        let (removed_slots, added_slots) = (removed.len(), slots.len());
        let added_lines = entries.len();
        self.slots.splice(removed, slots);
        self.lines.splice(first..resync, entries);
        for entry in self
            .lines
            .get_mut(first + added_lines..)
            .unwrap_or_default()
        {
            entry.start = to_u32((widen(entry.start) + inserted_end).saturating_sub(end));
            entry.first = to_u32((widen(entry.first) + added_slots).saturating_sub(removed_slots));
        }
        self.token_count = self.token_count + added_tokens - removed_tokens;
        let before = self.stamp;
        self.stamp = next_stamp();
        Ok(Change {
            old: first..resync,
            new: first..first + added_lines,
            before,
            after: self.stamp,
        })
    }

    /// Replaces the texts of `lines`, terminators included, with `text` (P-5.2).
    ///
    /// # Errors
    ///
    /// [`OutOfBounds`](ProgramErrorKind::OutOfBounds) unless
    /// `lines.start <= lines.end <= line_count()`, and the errors of
    /// [`replace`](Self::replace).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let mut program = Program::new("G0 X1\nG1 X2\nM30\n", Dialect::fanuc_mill())?;
    /// let change = program.replace_lines(1..2, "G1 X2\nG1 X3\n")?;
    /// assert_eq!(program.line_count(), 4);
    /// assert_eq!((change.old_lines(), change.new_lines()), (1..2, 1..3));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn replace_lines(
        &mut self,
        lines: Range<usize>,
        text: &str,
    ) -> Result<Change, ProgramError> {
        let count = self.line_count();
        if lines.start > lines.end || lines.end > count {
            return Err(ProgramError {
                kind: ProgramErrorKind::OutOfBounds {
                    start: lines.start,
                    end: lines.end,
                    limit: count,
                },
            });
        }
        // The entry after the last line holds the source length.
        let start = widen(self.entry(lines.start).start);
        let end = widen(self.entry(lines.end).start);
        self.replace(start..end, text)
    }

    /// Frees the spare capacity edits may leave, so that the program uses
    /// exactly its layout again (P-4.3).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let mut program = Program::new("G0 X1\nM30\n", Dialect::fanuc_mill())?;
    /// program.replace_lines(0..1, "")?;
    /// program.shrink_to_fit();
    /// assert_eq!(program.source(), "M30\n");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn shrink_to_fit(&mut self) {
        self.source.shrink_to_fit();
        self.lines.shrink_to_fit();
        self.slots.shrink_to_fit();
    }

    /// The program's stamp: unique to its source and dialect in the process,
    /// and kept by a clone (M-3.5).
    #[cfg(feature = "sim")]
    pub(crate) const fn stamp(&self) -> u64 {
        self.stamp
    }

    /// The index of the line whose text contains `offset`, the end of the
    /// source belonging to the last line.
    fn index_at(&self, offset: usize) -> usize {
        // Lines after the first start after the previous one, so the starts are
        // increasing; the last entry (the source length) is never the answer.
        let after = self
            .lines
            .partition_point(|entry| widen(entry.start) <= offset);
        after
            .saturating_sub(1)
            .min(self.line_count().saturating_sub(1))
    }

    /// Entry `index` of the line column.
    fn entry(&self, index: usize) -> LineEntry {
        self.lines.get(index).copied().unwrap_or_default()
    }
}

impl fmt::Debug for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Program")
            .field("dialect", &self.dialect.name())
            .field("bytes", &self.source.len())
            .field("lines", &self.line_count())
            .field("tokens", &self.token_count())
            .finish_non_exhaustive()
    }
}

/// One line of a [`Program`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X1\r\nN20 M30", Dialect::fanuc_mill())?;
/// let line = program.line(1).unwrap();
/// assert_eq!((line.index(), line.content(), line.start()), (1, "N20 M30", 7));
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Clone, Copy)]
pub struct Line<'p> {
    program: &'p Program,
    index: usize,
}

impl<'p> Line<'p> {
    /// The line's index in the program, from 0.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\nM30", Dialect::fanuc_mill())?;
    /// let indices: Vec<_> = program.lines().map(|l| l.index()).collect();
    /// assert_eq!(indices, [0, 1]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn index(&self) -> usize {
        self.index
    }

    /// The line without its terminator.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\r\nM30", Dialect::fanuc_mill())?;
    /// assert_eq!(program.line(0).unwrap().content(), "G0 X1");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn content(&self) -> &'p str {
        let text = self.text();
        text.get(..text.len() - terminator_len(text))
            .unwrap_or_default()
    }

    /// The terminator: `"\r\n"`, `"\n"`, `"\r"` or `""`.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\r\nM30", Dialect::fanuc_mill())?;
    /// let terminators: Vec<_> = program.lines().map(|l| l.terminator()).collect();
    /// assert_eq!(terminators, ["\r\n", ""]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn terminator(&self) -> &'p str {
        let text = self.text();
        text.get(text.len() - terminator_len(text)..)
            .unwrap_or_default()
    }

    /// The content followed by the terminator.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\r\nM30", Dialect::fanuc_mill())?;
    /// let joined: String = program.lines().map(|l| l.text()).collect();
    /// assert_eq!(joined, program.source());
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn text(&self) -> &'p str {
        self.program.source.get(self.span()).unwrap_or_default()
    }

    /// Where the line starts in the source.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\r\nM30", Dialect::fanuc_mill())?;
    /// assert_eq!(program.line(1).unwrap().start(), 7);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn start(&self) -> usize {
        widen(self.program.entry(self.index).start)
    }

    /// The byte range of the line's text, terminator included, in the source.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\r\nM30", Dialect::fanuc_mill())?;
    /// let span = program.line(0).unwrap().span();
    /// assert_eq!(&program.source()[span], "G0 X1\r\n");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn span(&self) -> Range<usize> {
        self.start()..widen(self.program.entry(self.index + 1).start)
    }

    /// The range `span` of the line, as token and match spans are, turned into
    /// the same range of the source (P-6.5). It is not checked against the
    /// line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("M30\nG0 X1", Dialect::fanuc_mill())?;
    /// let line = program.line(1).unwrap();
    /// let x = line.tokens().nth(2).unwrap();
    /// assert_eq!((x.span(), line.source_span(x.span())), (3..5, 7..9));
    /// assert_eq!(&program.source()[line.source_span(x.span())], "X1");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn source_span(&self, span: Range<usize>) -> Range<usize> {
        let start = self.start();
        start.saturating_add(span.start)..start.saturating_add(span.end)
    }

    /// The line's tokens; their spans are relative to the line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("M30\nG0 X1", Dialect::fanuc_mill())?;
    /// let texts: Vec<_> = program.line(1).unwrap().tokens().map(|t| t.text()).collect();
    /// assert_eq!(texts, ["G0", " ", "X1"]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    #[inline]
    pub fn tokens(&self) -> LineTokens<'p> {
        let program = self.program;
        let (entry, next) = (program.entry(self.index), program.entry(self.index + 1));
        let text = program
            .source
            .get(widen(entry.start)..widen(next.start))
            .unwrap_or_default();
        LineTokens {
            content: text
                .get(..text.len() - terminator_len(text))
                .unwrap_or_default(),
            slots: program
                .slots
                .get(widen(entry.first)..widen(next.first))
                .unwrap_or_default(),
        }
    }

    /// The number of tokens on the line.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1\n\nM30", Dialect::fanuc_mill())?;
    /// let counts: Vec<_> = program.lines().map(|l| l.token_count()).collect();
    /// assert_eq!(counts, [3, 0, 1]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn token_count(&self) -> usize {
        self.tokens().count()
    }

    /// The line's kind, block number and block skip.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lex::LineKind;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("(SETUP)\nN10 G0 X1", Dialect::fanuc_mill())?;
    /// assert_eq!(program.line(0).unwrap().facts().kind(), LineKind::Comment);
    /// assert_eq!(program.line(1).unwrap().facts().kind(), LineKind::Motion);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    #[inline]
    pub fn facts(&self) -> LineFacts {
        LineFacts::of(self.tokens(), self.program.dialect())
    }

    /// The dialect of the line's program.
    #[inline]
    pub(crate) const fn dialect(&self) -> &'p Dialect {
        self.program.dialect()
    }

    /// The line's kind (L-6.3) alone, read from the packed tokens: the same as
    /// `facts().kind()`, without decoding token texts.
    #[cfg(all(test, feature = "sim"))]
    pub(crate) fn kind(&self) -> LineKind {
        self.tokens().kind(self.program.dialect())
    }

    /// Whether the line is blank (L-6.3: nothing but spaces), read from the
    /// packed kinds alone.
    #[inline]
    pub(crate) fn is_blank(&self) -> bool {
        let mut tokens = self.tokens();
        while let Some((_, kind)) = tokens.next_extent() {
            if kind != Meta::SPACE {
                return false;
            }
        }
        true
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
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X1\nM30", Dialect::fanuc_mill())?;
/// let mut lines = program.lines();
/// assert_eq!(lines.next().map(|l| l.content()), Some("G0 X1"));
/// assert_eq!(lines.next().map(|l| l.content()), Some("M30"));
/// assert!(lines.next().is_none());
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone)]
pub struct Lines<'p> {
    program: &'p Program,
    front: usize,
    back: usize,
}

impl<'p> Iterator for Lines<'p> {
    type Item = Line<'p>;

    #[inline]
    fn next(&mut self) -> Option<Line<'p>> {
        if self.front == self.back {
            return None;
        }
        let line = self.program.line(self.front);
        self.front += 1;
        line
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.back - self.front;
        (len, Some(len))
    }
}

impl DoubleEndedIterator for Lines<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front == self.back {
            return None;
        }
        self.back -= 1;
        self.program.line(self.back)
    }
}

impl<'p> Lines<'p> {
    /// The source text of the lines not yet yielded, terminators included, and
    /// where it starts in the source.
    #[inline]
    pub(crate) fn rest(&self) -> (&'p [u8], usize) {
        let start = widen(self.program.entry(self.front).start);
        let end = widen(self.program.entry(self.back).start);
        let text = self.program.source.as_bytes().get(start..end);
        (text.unwrap_or_default(), start)
    }

    /// Skips the lines that end before byte `offset` of the source; never
    /// moves back, never past the last line.
    #[inline]
    pub(crate) fn skip_to(&mut self, offset: usize) {
        let program = self.program;
        // Most often the offset is in the next line to read.
        if offset < widen(program.entry(self.front + 1).start) {
            return;
        }
        // Else the last line left that starts at or before it.
        let left = program.lines.get(self.front..self.back).unwrap_or_default();
        let starting = left.partition_point(|entry| widen(entry.start) <= offset);
        self.front = (self.front + starting.saturating_sub(1)).min(self.back);
    }

    /// Skips every line not yet yielded.
    #[inline]
    pub(crate) fn finish(&mut self) {
        self.front = self.back;
    }
}

impl ExactSizeIterator for Lines<'_> {}

impl FusedIterator for Lines<'_> {}

/// An iterator over the tokens of a program [`Line`].
///
/// Created by [`Line::tokens`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lex::TokenKind;
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X1 (rapid)", Dialect::fanuc_mill())?;
/// let line = program.line(0).unwrap();
/// let comment = line.tokens().find(|t| matches!(t.kind(), TokenKind::Comment));
/// assert_eq!(comment.map(|t| t.span()), Some(6..13));
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Clone)]
pub struct LineTokens<'p> {
    /// The line's content; token starts are offsets into it.
    content: &'p str,
    /// The slots not yet read.
    slots: &'p [Slot],
}

impl fmt::Debug for LineTokens<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LineTokens")
            .field("remaining", &self.clone().count())
            .finish_non_exhaustive()
    }
}

impl<'p> Iterator for LineTokens<'p> {
    type Item = Token<'p>;

    #[inline]
    fn next(&mut self) -> Option<Token<'p>> {
        let (record, rest) = self.slots.split_first()?;
        let [start, meta] = record.0;
        let meta = Meta(meta);
        let (value, rest) = match rest.split_first() {
            Some((value, after)) if meta.has_value() => (value.as_value(), after),
            _ => (0, rest),
        };
        self.slots = rest;
        // A token ends where the next one starts, or at the end of the content.
        let end = rest
            .first()
            .map_or(self.content.len(), |next| widen(next.0[0]));
        let start = widen(start);
        let text = self.content.get(start..end).unwrap_or_default();
        Some(Token::from_parts(
            meta.kind(text, value),
            text,
            start,
            meta.diagnostic(),
        ))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        // Between one slot per token and two.
        (self.slots.len().div_ceil(2), Some(self.slots.len()))
    }

    fn count(self) -> usize {
        let mut slots = self.slots;
        let mut count = 0;
        while let Some((record, rest)) = slots.split_first() {
            count += 1;
            slots = if Meta(record.0[1]).has_value() {
                rest.get(1..).unwrap_or_default()
            } else {
                rest
            };
        }
        count
    }
}

impl FusedIterator for LineTokens<'_> {}

impl<'p> LineTokens<'p> {
    /// Steps over the next token without decoding it; gives its end and its
    /// packed kind.
    #[inline]
    fn next_extent(&mut self) -> Option<(usize, u8)> {
        let (record, rest) = self.slots.split_first()?;
        let meta = Meta(record.0[1]);
        self.slots = if meta.has_value() {
            rest.get(1..).unwrap_or_default()
        } else {
            rest
        };
        let end = self
            .slots
            .first()
            .map_or(self.content.len(), |next| widen(next.0[0]));
        Some((end, meta.kind_byte()))
    }

    /// Steps over the next token without decoding it; gives its end and
    /// whether it is a comment.
    #[inline]
    pub(crate) fn next_comment_extent(&mut self) -> Option<(usize, bool)> {
        self.next_extent()
            .map(|(end, kind)| (end, kind == Meta::COMMENT))
    }

    /// The next token's kind, read from its packed slots; its text is sliced
    /// only for an expression or a number out of range, whose value it is.
    #[cfg(feature = "sim")]
    #[inline]
    pub(crate) fn next_kind(&mut self) -> Option<TokenKind<'p>> {
        self.next_kind_flagged().map(|(kind, _)| kind)
    }

    /// The next token's kind, as [`next_kind`](Self::next_kind) gives it, and
    /// whether the lexer found a problem in the token.
    #[cfg(feature = "sim")]
    #[inline]
    pub(crate) fn next_kind_flagged(&mut self) -> Option<(TokenKind<'p>, bool)> {
        let (record, rest) = self.slots.split_first()?;
        let [start, meta] = record.0;
        let meta = Meta(meta);
        let (value, rest) = match rest.split_first() {
            Some((value, after)) if meta.has_value() => (value.as_value(), after),
            _ => (0, rest),
        };
        self.slots = rest;
        let text = if meta.has_text_value() {
            let end = rest
                .first()
                .map_or(self.content.len(), |next| widen(next.0[0]));
            self.content.get(widen(start)..end).unwrap_or_default()
        } else {
            ""
        };
        Some((meta.kind(text, value), meta.has_diagnostic()))
    }

    /// The line's kind (L-6.3), from the tokens not yet read: all of them on a
    /// fresh iterator.
    #[cfg(feature = "sim")]
    #[inline]
    pub(crate) fn kind(mut self, dialect: &Dialect) -> LineKind {
        line_kind(core::iter::from_fn(|| self.next_kind()), dialect)
    }

    /// The line's kind, as [`kind`](Self::kind) gives it, from the same pass
    /// that shows `see` each token. Without a [`SeeTokens::ACTIVE`] watcher it
    /// is that pass alone, so that the walk pays nothing for one.
    #[cfg(feature = "sim")]
    #[inline]
    pub(crate) fn kind_seeing<S: SeeTokens<'p>>(
        mut self,
        dialect: &Dialect,
        see: &mut S,
    ) -> LineKind {
        if !S::ACTIVE {
            return self.kind(dialect);
        }
        line_kind(
            core::iter::from_fn(|| {
                let (kind, issue) = self.next_kind_flagged()?;
                see.see(kind, issue);
                Some(kind)
            }),
            dialect,
        )
    }

    /// The next word's address and value, stepping over other tokens without
    /// decoding them.
    #[cfg(feature = "sim")]
    #[inline]
    pub(crate) fn next_word_value(&mut self) -> Option<(char, Value<'p>)> {
        loop {
            let (record, rest) = self.slots.split_first()?;
            if Meta(record.0[1]).has_value() {
                if let Some(TokenKind::Word { address, value }) = self.next_kind() {
                    return Some((address, value));
                }
            } else {
                self.slots = rest;
            }
        }
    }

    /// The next word with `address` (in upper case), decoding no other token.
    #[inline]
    pub(crate) fn next_word(&mut self, address: u8) -> Option<Token<'p>> {
        loop {
            let (record, rest) = self.slots.split_first()?;
            let meta = Meta(record.0[1]);
            if !meta.has_value() {
                self.slots = rest;
            } else if meta.address() == address {
                return self.next();
            } else {
                self.slots = rest.get(1..).unwrap_or_default();
            }
        }
    }
}

/// What watches the tokens of the lines a walk reads (N-2.7): each token's
/// kind, and whether the lexer found a problem in it.
#[cfg(feature = "sim")]
pub(crate) trait SeeTokens<'p> {
    /// Whether it watches at all; `()` does not.
    const ACTIVE: bool;

    /// Takes in one token.
    fn see(&mut self, kind: TokenKind<'p>, issue: bool);
}

#[cfg(feature = "sim")]
impl SeeTokens<'_> for () {
    const ACTIVE: bool = false;

    #[inline]
    fn see(&mut self, _: TokenKind<'_>, _: bool) {}
}

/// The lines an edit changed (P-5.4): the lines
/// [`old_lines`](Self::old_lines) were replaced by the lines
/// [`new_lines`](Self::new_lines), from the same index on. Two changes are
/// equal when they name the same lines, and print as those lines.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
///
/// let mut program = Program::new("G0 X1\nM30\n", Dialect::fanuc_mill())?;
/// let change = program.replace_lines(1..1, "G1 X2\nG1 X3\n")?;
/// // Two lines inserted before line 1, none replaced.
/// assert_eq!((change.old_lines(), change.new_lines()), (1..1, 1..3));
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Clone)]
pub struct Change {
    old: Range<usize>,
    new: Range<usize>,
    /// The program's stamps before and after the edit (M-3.5).
    #[cfg_attr(
        not(feature = "sim"),
        allow(dead_code, reason = "read by the state index")
    )]
    before: u64,
    #[cfg_attr(
        not(feature = "sim"),
        allow(dead_code, reason = "read by the state index")
    )]
    after: u64,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "a change prints as its lines, as it did before it had stamps"
)]
impl fmt::Debug for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Change")
            .field("old", &self.old)
            .field("new", &self.new)
            .finish()
    }
}

impl PartialEq for Change {
    fn eq(&self, other: &Self) -> bool {
        (&self.old, &self.new) == (&other.old, &other.new)
    }
}

impl Eq for Change {}

impl Hash for Change {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (&self.old, &self.new).hash(state);
    }
}

impl Change {
    /// The lines replaced, numbered as before the edit.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let mut program = Program::new("G0 X1\nG1 X2\nM30\n", Dialect::fanuc_mill())?;
    /// let change = program.replace_lines(0..2, "")?;
    /// assert_eq!(change.old_lines(), 0..2);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn old_lines(&self) -> Range<usize> {
        self.old.clone()
    }

    /// The lines that replaced them, numbered as after the edit.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::Program;
    ///
    /// let mut program = Program::new("G0 X1\nG1 X2\nM30\n", Dialect::fanuc_mill())?;
    /// let change = program.replace_lines(0..2, "")?;
    /// assert_eq!(change.new_lines(), 0..0);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn new_lines(&self) -> Range<usize> {
        self.new.clone()
    }

    /// The program's stamp before the edit (M-3.5).
    #[cfg(feature = "sim")]
    pub(crate) const fn before(&self) -> u64 {
        self.before
    }

    /// The program's stamp after the edit (M-3.5).
    #[cfg(feature = "sim")]
    pub(crate) const fn after(&self) -> u64 {
        self.after
    }
}

/// A line's entry in the line column.
#[derive(Clone, Copy, Default)]
struct LineEntry {
    /// Where the line starts in the source.
    start: u32,
    /// The index of its first slot in the token column.
    first: u32,
}

/// Eight bytes of the token column: a token's record (where it starts, and its
/// [`Meta`]), or the value of the word recorded just before it.
#[derive(Clone, Copy)]
struct Slot([u32; 2]);

impl Slot {
    const fn record(start: u32, meta: Meta) -> Self {
        Self([start, meta.0])
    }

    fn value(value: i64) -> Self {
        let bits = u64::from_le_bytes(value.to_le_bytes());
        let low = u32::try_from(bits & 0xffff_ffff).unwrap_or_default();
        let high = u32::try_from(bits >> 32).unwrap_or_default();
        Self([low, high])
    }

    fn as_value(self) -> i64 {
        let [low, high] = self.0;
        let bits = (u64::from(high) << 32) | u64::from(low);
        i64::from_le_bytes(bits.to_le_bytes())
    }
}

/// Kind, address, diagnostic and scale of a token, packed in 32 bits:
/// kind in bits 0–7, address in 8–15, diagnostic code in 16–23, scale in 24–31.
#[derive(Clone, Copy)]
struct Meta(u32);

impl Meta {
    const SPACE: u8 = 0;
    const COMMENT: u8 = 1;
    const SKIP: u8 = 2;
    const DELIMITER: u8 = 3;
    const MACRO: u8 = 4;
    const OTHER: u8 = 5;
    /// The first of the kinds that are words and have a value slot.
    const NUMBER: u8 = 6;
    const EXPRESSION: u8 = 7;
    const OUT_OF_RANGE: u8 = 8;

    /// The packed word of a token, and the value of a word.
    fn pack(token: &Token<'_>) -> (Self, Option<i64>) {
        let (kind, address, scale, value) = match token.kind() {
            TokenKind::Word { address, value } => {
                let address = u8::try_from(address).unwrap_or(b'?');
                match value {
                    Value::Number(n) => (Self::NUMBER, address, n.scale(), Some(n.mantissa())),
                    Value::Expression(text) => (Self::EXPRESSION, address, 0, Some(len_i64(text))),
                    Value::OutOfRange(text) => {
                        (Self::OUT_OF_RANGE, address, 0, Some(len_i64(text)))
                    }
                }
            }
            TokenKind::Space => (Self::SPACE, 0, 0, None),
            TokenKind::Comment => (Self::COMMENT, 0, 0, None),
            TokenKind::Skip => (Self::SKIP, 0, 0, None),
            TokenKind::Delimiter => (Self::DELIMITER, 0, 0, None),
            TokenKind::Macro => (Self::MACRO, 0, 0, None),
            TokenKind::Other => (Self::OTHER, 0, 0, None),
        };
        let code = token.code().map_or(0, DiagnosticCode::to_u8);
        let packed = u32::from_le_bytes([kind, address, code, scale]);
        (Self(packed), value)
    }

    /// Whether the token is a word, followed by a value slot.
    const fn has_value(self) -> bool {
        self.0 & 0xff >= Self::NUMBER as u32
    }

    /// Whether the value of the word is a piece of its text: an expression or
    /// a number out of range.
    #[cfg(feature = "sim")]
    const fn has_text_value(self) -> bool {
        matches!(self.kind_byte(), Self::EXPRESSION | Self::OUT_OF_RANGE)
    }

    /// The kind byte: one of the constants above.
    const fn kind_byte(self) -> u8 {
        self.0.to_le_bytes()[0]
    }

    /// The address of a word, in upper case; 0 for other tokens.
    const fn address(self) -> u8 {
        self.0.to_le_bytes()[1]
    }

    #[inline]
    fn kind(self, text: &str, value: i64) -> TokenKind<'_> {
        let [kind, address, _, scale] = self.0.to_le_bytes();
        let address = char::from(address);
        let tail = || {
            let len = usize::try_from(value).unwrap_or(0);
            text.get(text.len().saturating_sub(len)..)
                .unwrap_or_default()
        };
        match kind {
            Self::SPACE => TokenKind::Space,
            Self::COMMENT => TokenKind::Comment,
            Self::SKIP => TokenKind::Skip,
            Self::DELIMITER => TokenKind::Delimiter,
            Self::MACRO => TokenKind::Macro,
            Self::NUMBER => TokenKind::Word {
                address,
                value: Value::Number(Decimal::from_valid_parts(value, scale)),
            },
            Self::EXPRESSION => TokenKind::Word {
                address,
                value: Value::Expression(tail()),
            },
            Self::OUT_OF_RANGE => TokenKind::Word {
                address,
                value: Value::OutOfRange(tail()),
            },
            _ => TokenKind::Other,
        }
    }

    /// Whether the lexer found a problem in the token.
    #[cfg(feature = "sim")]
    const fn has_diagnostic(self) -> bool {
        self.0.to_le_bytes()[2] != 0
    }

    fn diagnostic(self) -> Option<DiagnosticCode> {
        DiagnosticCode::from_u8(self.0.to_le_bytes()[2])
    }
}

/// Lexes a line's content into `slots`, token starts relative to the line;
/// returns the number of tokens.
fn lex_line(content: &str, dialect: &Dialect, slots: &mut Vec<Slot>) -> usize {
    let mut count = 0;
    for token in tokens(content, dialect) {
        let (meta, value) = Meta::pack(&token);
        slots.push(Slot::record(to_u32(token.span().start), meta));
        if let Some(value) = value {
            slots.push(Slot::value(value));
        }
        count += 1;
    }
    count
}

/// The length of an expression's text, for its value slot.
fn len_i64(text: &str) -> i64 {
    i64::try_from(text.len()).unwrap_or(i64::MAX)
}

/// The length of the line terminator at the end of a line's text.
fn terminator_len(text: &str) -> usize {
    match text.as_bytes() {
        [.., b'\r', b'\n'] => 2,
        [.., b'\r' | b'\n'] => 1,
        _ => 0,
    }
}

/// A stamp no program has had (M-3.5). 2^64 stamps last more than five
/// centuries at a billion a second, so the counter never wraps.
fn next_stamp() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// An offset of a source that passed [`offset_limit`].
fn to_u32(offset: usize) -> u32 {
    u32::try_from(offset).unwrap_or(u32::MAX)
}

/// A stored offset as `usize`; `u32` always fits on the targets nclex supports.
fn widen(offset: u32) -> usize {
    usize::try_from(offset).unwrap_or(usize::MAX)
}

/// A line and a column of a program's source, both from 0, as editors count
/// them (P-6.1): the line is the number of line terminators before the
/// position, and the column the length of the line's text before it, in the
/// [`ColumnUnit`] it was asked in.
///
/// A source that ends with a terminator has one position line more than it
/// has lines: the empty line an editor shows after the last terminator.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::{ColumnUnit, Position, Program};
///
/// let program = Program::new("G0 X1\nM30\n", Dialect::fanuc_mill())?;
/// assert_eq!(program.line_count(), 2);
/// let end = program.position(program.source().len(), ColumnUnit::Utf16);
/// assert_eq!(end, Some(Position { line: 2, column: 0 }));
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    /// The line, from 0.
    pub line: usize,
    /// The column, from 0.
    pub column: usize,
}

/// How a column is counted (P-6.2): the three position encodings of the
/// Language Server Protocol 3.17.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::{ColumnUnit, Program};
///
/// // é is two bytes, one character and one UTF-16 unit.
/// let program = Program::new("(\u{e9})X1", Dialect::fanuc_mill())?;
/// let columns: Vec<_> = [ColumnUnit::Bytes, ColumnUnit::Chars, ColumnUnit::Utf16]
///     .into_iter()
///     .map(|unit| program.position(4, unit).unwrap().column)
///     .collect();
/// assert_eq!(columns, [4, 3, 3]);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnUnit {
    /// Bytes of UTF-8: the protocol's `utf-8`.
    Bytes,
    /// Characters, Unicode scalar values as Rust's `char`: the protocol's
    /// `utf-32`. A letter followed by a combining accent is two characters.
    Chars,
    /// UTF-16 code units, as JavaScript counts: the protocol's `utf-16`, its
    /// default.
    Utf16,
}

impl ColumnUnit {
    /// The width of `c` in this unit.
    const fn width(self, c: char) -> usize {
        match self {
            Self::Bytes => c.len_utf8(),
            Self::Chars => 1,
            Self::Utf16 => c.len_utf16(),
        }
    }

    /// The length of `text` in this unit.
    fn count(self, text: &str) -> usize {
        match self {
            Self::Bytes => text.len(),
            Self::Chars => text.chars().count(),
            Self::Utf16 => text.chars().map(char::len_utf16).sum(),
        }
    }
}

/// Why a program could not be built.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::Program;
///
/// let mut program = Program::new("G0 X1\n", Dialect::fanuc_mill())?;
/// let error = program.replace(0..99, "").unwrap_err();
/// assert_eq!(error.to_string(), "out-of-bounds: the range 0..99 is not within 0..6");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramError {
    kind: ProgramErrorKind,
}

impl ProgramError {
    /// What was wrong.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::program::ProgramErrorKind;
    /// use nclex::program::Program;
    ///
    /// let mut program = Program::new("(Ä)\n", Dialect::fanuc_mill())?;
    /// let error = program.replace(2..3, "").unwrap_err();
    /// assert_eq!(error.kind(), ProgramErrorKind::NotCharBoundary { offset: 2 });
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn kind(&self) -> ProgramErrorKind {
        self.kind
    }
}

/// The kind of a [`ProgramError`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::program::ProgramErrorKind;
/// use nclex::program::Program;
///
/// let mut program = Program::new("G0 X1\nM30\n", Dialect::fanuc_mill())?;
/// let error = program.replace_lines(1..5, "").unwrap_err();
/// assert_eq!(error.kind(), ProgramErrorKind::OutOfBounds { start: 1, end: 5, limit: 2 });
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ProgramErrorKind {
    /// The source is longer than `u32::MAX` bytes.
    TooLarge {
        /// The source's length in bytes.
        len: usize,
    },
    /// An edit's range is reversed or ends past the source (or past the last
    /// line, for a line edit).
    OutOfBounds {
        /// The start of the range.
        start: usize,
        /// The end of the range.
        end: usize,
        /// The source length, or the line count for a line edit.
        limit: usize,
    },
    /// An end of an edit's range is inside a character.
    NotCharBoundary {
        /// The offending offset.
        offset: usize,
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
            ProgramErrorKind::OutOfBounds { start, end, limit } => write!(
                f,
                "out-of-bounds: the range {start}..{end} is not within 0..{limit}"
            ),
            ProgramErrorKind::NotCharBoundary { offset } => write!(
                f,
                "not-char-boundary: the offset {offset} is inside a character"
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
