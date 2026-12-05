# Program store specification

Status: **normative from M2**. A `Program` holds a whole program in one buffer and
answers questions about its lines and tokens without creating an object per line
or per token. It adds no lexical rules of its own: everything it reports is what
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
The `program_memory` test checks the exact figure, so any change to the layout is
deliberate.

**P-4.4** Looking up a line by index is O(1); by offset, O(log lines). Iterating a
line's tokens allocates nothing, and counting them takes time proportional to
their number.

[`text::lines`]: lexical.md#1-programs-and-lines
[`lex::tokens`]: lexical.md#4-tokens-of-a-line
