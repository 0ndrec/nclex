# Streaming and decoding specification

Status: **normative from M2**. A `stream::Reader` reads a program from any
`BufRead` one line at a time, in memory bounded by its longest line, so that a
pass over a file of any size needs no buffer for the whole file. `text::decode`
turns the bytes of a whole file into text the way the reference does. Neither
adds lexical rules: lines and tokens are those the [lexical specification]
defines, and the tests compare them with [`text::lines`] and [`lex::tokens`].

## 1. Decoding a whole file

**R-1.1 Rule.** `text::decode(bytes)` decodes as the reference does, in this
order:

1. Bytes that start with the UTF-8 byte order mark `EF BB BF` are UTF-8: the mark
   is dropped, and each invalid sequence becomes U+FFFD.
2. Otherwise, valid UTF-8 is UTF-8.
3. Otherwise, bytes that are all defined in Windows-1251 are Windows-1251 (every
   byte but `98`).
4. Otherwise, the bytes are Latin-1, which defines every byte.

**R-1.2 Result.** The result is the text, the encoding (`Utf8`, `Cp1251` or
`Latin1`) and whether a byte order mark was dropped. Text that needed no change
(steps 2, and step 1 with valid UTF-8 after the mark) is borrowed, not copied.

**R-1.3 Replacement.** Invalid UTF-8 after a byte order mark is replaced one
maximal invalid subsequence at a time (the Unicode recommendation that the
reference follows too).

## 2. Reading lines

**R-2.1 Lines.** A reader yields the lines of the decoded text, as
`text::lines` would split the whole of it (L-1): in order, with the same content
and terminator, and at least one line (an empty input is one empty line). A
`\r` that ends one read of the underlying `BufRead` and a `\n` that starts the
next are one `\r\n` terminator.

**R-2.2 Positions.** Each line has its index, from 0, and the offset of its start
in the decoded text, as a 64-bit number, so that streams longer than 4 GiB are
read too.

**R-2.3 Tokens and facts.** A line's tokens are `lex::tokens(content, dialect)`
and its facts `LineFacts::of` them (L-6), for the reader's dialect.

**R-2.4 Encoding.** A reader decodes with one encoding, chosen when it is made:
`Utf8` (the default), `Cp1251` or `Latin1`. With `Utf8`, a byte order mark at
the very start is dropped. With `Cp1251`, the byte `98`, which Windows-1251 leaves
undefined, is U+0098, as in Latin-1. A stream cannot be decoded by the whole-file rule
(R-1.1), which needs all of it first; a caller that wants that rule decodes the
whole file with `text::decode`.

## 3. Errors

**R-3.1 Invalid UTF-8.** With `Utf8`, a line that is not valid UTF-8 is an
`invalid-utf8` error, which gives the line's index and the offset of the first
invalid byte in the line's bytes.

**R-3.2 Line length.** A reader may be given a limit on the bytes of a line,
terminator excluded. A longer line is a `line-too-long` error, with the line's
index and the limit; the reader stops reading it once the limit is passed, so the
limit also bounds its memory. Without a limit, a line may be of any length.

**R-3.3 Input errors.** An error of the underlying `BufRead` is an `io` error
with the line's index and the original error as its source. An `Interrupted`
error is retried, as `BufRead` users do.

**R-3.4 After an error.** After an error a reader yields nothing more.

## 4. Memory and time

**R-4.1** A reader keeps one line at a time. Its memory is that of its `BufRead`
and a buffer as long as the longest line read so far (or, with a limit, at most
the limit); reading lines no longer than the longest one so far allocates
nothing.

**R-4.2** Reading is linear in the input: every byte is examined a bounded number
of times.

[lexical specification]: lexical.md
[`text::lines`]: lexical.md#1-programs-and-lines
[`lex::tokens`]: lexical.md#4-tokens-of-a-line
