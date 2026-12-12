# Program store specification

Status: **normative from M2**; section 6 from M6. A `Program` holds a whole program in one buffer and
answers questions about its lines and tokens without creating an object per line
or per token; it takes edits that lex only the lines they change. It adds no lexical rules of its own: everything it reports is what
the [lexical specification](lexical.md) defines, and it is tested against
[`text::lines`] and [`lex::tokens`] directly.

## 1. Contents

**P-1.1 Source.** A program owns its source text. `source()` returns it unchanged.

**P-1.2 Dialect.** A program is lexed with one dialect, which it owns.

**P-1.3 Size.** Offsets are stored as 32-bit integers, so a source holds at most
`u32::MAX` bytes (4 GiB − 1). A larger source is refused with the error
`too-large`; it is never truncated.

## 2. Lines

**P-2.1** The lines of a program are those of `text::lines(source)` (L-1), in
order, with the same content, terminator and start offset. A program therefore
has at least one line, and the line texts join to the source.

**P-2.2 Index.** Lines are numbered from 0. `line(i)` returns line `i`, or none
past the end; `line_count()` is the number of lines.

**P-2.3 Offset lookup.** `line_at(offset)` returns the line whose text (content
and terminator) contains the byte `offset`. The offset `source().len()` belongs to
the last line, so that a cursor at the end of the text has a line; a larger
offset has none.

## 3. Tokens

**P-3.1** The tokens of line `i` are those of `lex::tokens(content, dialect)` for
that line's content: the same kinds, values, texts, spans (relative to the line)
and diagnostics, in order.

**P-3.2** `token_count()` is the total number of tokens of all lines.

**P-3.3 Facts.** The facts of a line are `LineFacts::of` its tokens (L-6).

## 4. Memory and time

**P-4.1** Building a program lexes every line once.

**P-4.2** Once built, a program uses at most the source size + 8 bytes per line +
24 bytes per token + a constant of heap memory (goal G6). Measured by the
`program_memory` test.

**P-4.3 Layout.** The heap memory of a program is exactly predictable: the source,
8 bytes per line plus 8, 8 bytes per token, and 8 more bytes per word (its value).
This holds for a program just built, and after `shrink_to_fit()`; edits (section
5) may leave spare capacity, as a growing `Vec` does. The `program_memory` test
checks the exact figure, so any change to the layout is deliberate.

**P-4.4** Looking up a line by index is O(1); by offset, O(log lines). Iterating a
line's tokens allocates nothing, and counting them takes time proportional to
their number.

## 5. Edits

**P-5.1 Byte edit.** `replace(range, text)` replaces the bytes `range` of the
source with `text`. The range must satisfy `start <= end <= source().len()`, or
the edit is refused with `out-of-bounds`; both ends must be character boundaries,
or it is refused with `not-char-boundary`; a result longer than `u32::MAX` bytes
is refused with `too-large` (P-1.3). A refused edit changes nothing.

**P-5.2 Line edit.** `replace_lines(lines, text)` replaces the texts of `lines`,
terminators included, with `text`: it is `replace` of the span from the start of
line `lines.start` to the start of line `lines.end` (the end of the source when
`lines.end` is `line_count()`). The range must satisfy
`start <= end <= line_count()`, or the edit is refused with `out-of-bounds`.
Replacing lines with text that does not end in a terminator joins it to the line
that follows, exactly as in the edited source.

**P-5.3 Result.** After an edit, the program is indistinguishable from
`Program::new` of the edited source with the same dialect: the same source, lines,
tokens, facts and counts.

**P-5.4 Change.** An edit reports the lines it changed as a `Change`: the old
lines `old_lines()` were replaced by the new lines `new_lines()`, and both ranges
start at the same index. Lines before that index are untouched. The lines after
`old_lines()` keep their text and tokens and follow `new_lines()`, renumbered by
`new_lines().len() - old_lines().len()`.

**P-5.5 Locality.** `old_lines()` holds only the lines whose text overlaps the
edited bytes (the closed range `start..=end`, so an insertion touches the line it
is in), and at most the one line before them, when the edit starts at the start of
a line and the line before ends with `\r` (a `\n` arriving there would join them).
Only the lines of `new_lines()` are lexed: an edit never lexes an unchanged line.

**P-5.6 Cost.** Besides lexing `new_lines()`, an edit moves the source and the
columns after the edit, and adjusts the line column after it: time linear in the
size of the program with a small constant, and no work proportional to the tokens
of the unchanged lines beyond moving them.

## 6. Source positions

**P-6.1 Positions.** A position is a line and a column, both counted from 0, as
editors count them: its line is the number of line terminators (L-1.1) before the
offset, and its column is the length of the text from the start of that line to
the offset. A source that ends with a terminator therefore has one position line
more than it has lines: the empty line an editor shows after the last
terminator, which is not a line of the program (L-1.2). Its only position is
column 0, at the end of the source.

**P-6.2 Units.** A column is counted in one of three units: bytes of UTF-8,
characters (Unicode scalar values) or UTF-16 code units. They are the three
position encodings of the Language Server Protocol 3.17: `utf-8`, `utf-32`, and
`utf-16`, its default and the way JavaScript counts. A character is not what a
reader sees as one: a letter followed by a combining accent is two characters.

**P-6.3 Offset to position.** `position(offset, unit)` gives the position of the
byte `offset`. There is none when the offset is past the end of the source,
inside a character, or between the `\r` and the `\n` of a `\r\n` terminator,
which editors treat as one line break. An offset at the start of a terminator is
at the end of its line's content.

**P-6.4 Position to offset.** `offset(position, unit)` is the inverse: for every
offset that has a position, `offset` of that position is the offset. A column
past the end of the line's content means the end of the content, as the Language
Server Protocol prescribes. There is no offset when the line is past the last
position line, or when the column falls inside a character: in UTF-16, between
the two units of a character outside the Basic Multilingual Plane; in bytes,
inside a character of several bytes.

**P-6.5 Spans in the source.** Token spans and match spans are relative to their
line (P-3.1, S-2.6). `Line::source_span(span)` turns a range of the line into the
same range of the source by adding the line's start; it does not check that the
range lies in the line. `Match::source_span()` is the match's range in the
source.

**P-6.6 Token at an offset.** `token_at(offset)` gives the token that contains
the byte `offset`, with its line: the token whose range in the source has
`start <= offset < end`. An offset at the end of a line's content, in a
terminator or past the end of the source has none. A cursor sits between two
bytes, so a caller that wants the token before the cursor asks for the offset
before it.

**P-6.7 Cost.** `position` finds the line in O(log lines) and then reads the
line from its start to the offset; `offset` finds the line in O(1) and reads the
line up to the column; `token_at` finds the line in O(log lines) and reads its
tokens up to the offset. None of them allocates.

[`text::lines`]: lexical.md#1-programs-and-lines
[`lex::tokens`]: lexical.md#4-tokens-of-a-line
