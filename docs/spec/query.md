# Query specification

Status: **normative from M2**; S-3.4 from M6, S-3.5 from 0.7.2. Queries find
things in the lines of a [`Program`](program.md): text, words and G/M codes,
tool changes, tool loads, motion-mode lines, blocks by number and the starts of programs. They give the reference's answers (the search,
tool-stop, mode-stop and go-to-block functions of nctab 0.2.1), and the
differential test compares them; the differences are marked **Deviation** and
listed in [compatibility with nctab](../compatibility.md). A query reads lines in
order, once, and allocates nothing per line or per match.

## 1. Which lines

**S-1.1 Lines.** A query searches the lines an iterator of program lines yields:
`Program::lines()` for all of them, or `Program::lines_in(range)` for lines
`range` (clamped to the program, so a range past the end yields fewer lines or
none). Line indices in results are those of the program.

## 2. Search

**S-2.1 Text.** `Query::text(literal)` finds the occurrences of `literal` in the
content of each line, left to right, without overlap. An empty literal finds
nothing. Lines whose kind is `blank` (L-6.3) are not searched.

**S-2.2 Case.** By default, ASCII letters match either case
(`case_sensitive(false)`); `case_sensitive(true)` matches exactly.
**Deviation:** the reference also folds the case of non-ASCII letters; nclex
compares every non-ASCII character exactly. Programs use ASCII outside comments,
so only searches in comments can differ.

**S-2.3 Comments.** An occurrence that lies wholly inside a comment token is
skipped, unless the query is `in_comments(true)`. An occurrence that only
overlaps a comment counts.

**S-2.4 Word.** `Query::word(address)` finds the word tokens with that address
(compared in upper case). Conditions narrow it: `value(v)` (repeatable: any of
the values), `min(v)` and `max(v)` (inclusive). Values compare by number, so
`F300` and `F300.0` are equal. With any condition, a word whose value is not a
number (a macro value or an expression) does not match. **Deviation:** a number
of more than 18 digits (L-5.2) never satisfies a condition; the reference
compares it.

**S-2.5 Code.** `Query::code(code)` takes `G` or `M` (either case) followed by
digits and an optional fraction, such as `G01`, `g0`, `M8` or `G54.1`, and finds
the words with that address and that value: `G01` finds `G1`, `G01` and `G1.0`.
Any other code is refused with the error `bad-code`. **Deviation:** so is a
code whose number does not fit in 18 digits (L-5.2); the reference accepts it.

**S-2.6 Matches.** A match gives its line, the byte range of the occurrence in
the line's content, the same range in the source ([P-6.5](program.md#6-source-positions)),
the matched text, and the line's block number (L-6.1). Matches come in order of
line, then of position.

## 3. Navigation

**S-3.1 Tool changes.** `tool_changes(lines, address)` yields the lines whose
first word with `address` (in practice `T`) selects a different tool from the
last tool change before it: its tool is the word's value when that is an integer
number, and none otherwise; when the line's dialect has tool offset digits
(D-1.8), the value from 0 without them, so `T0101` then `T0102` is one
change, and none for a negative value. A line whose tool is none is always a change; a line
whose tool equals the last change's tool is not. The first line with the
address is a change.

**S-3.2 Motion modes.** `motion_mode_lines(lines)` yields the lines that have a
`G` word whose code has the effect `rapid`, `linear`, `arc-cw` or `arc-ccw` in
the program's dialect ([D-1.4](dialect.md), L-6.3): in the built-in dialects
`G0`, `G01`, `G2.0`, …

**S-3.3 Blocks.** `block(lines, number)` is the first line whose block number
(L-6.1) is `number`, or none.

**S-3.4 Programs.** A line *starts a program* when its first word with the
address `O` (fixed, L-6.3) has an integer value, its program number, whatever
else the line holds: `O1000`, `O1000 (PART)`, `N5 O1000`, `%O0010`. `O1.5` and
`O#1` start none. A number after `:` (`:1000`) starts none either: no dialect
makes `:` an address, and the lexer reads it as an `Other` token (L-4.11).
`program_index(lines)` reads the lines once and gives the
program starts, in line order, and the line of the first start with a given
number in O(log n) of the starts: a caller that meets a call such as
`M98 P1000` or `G65 P1000` finds its target without scanning the program again.
Which words call a program is the caller's to say: nclex finds targets, and
neither finds nor follows calls. The index borrows the program, so the program
cannot change while the index exists.

**S-3.5 Tool loads.** `tool_loads(lines)` yields the lines where a tool is
loaded: put in the spindle, or turned to the cutting position on a turret.
Each comes with its tool, the tool of the state after the line
([M-2.5](state.md)): the value of the last tool word up to the line, the line
included, when that is an integer number, without the dialect's tool offset
digits ([D-1.8](dialect.md)); none otherwise, and before any tool word. As in
the state, the words of blank, comment and header lines (L-6.3) count for
nothing, those of a skipped block count, and only the lines that `lines`
yields are read. A line *loads* a tool:

1. when a code of the dialect has the effect `tool-change`
   ([D-1.4](dialect.md)), as `M6` has in the built-in dialects but
   `fanuc-turn`: if one of its `G` or `M` words has a code with that effect.
   A tool word alone selects the next tool and loads nothing: in `T1 M6`,
   `G0 X0 T2`, `M6` the tool 2 is loaded on the third line, where S-3.1 finds
   its change on the second;
2. otherwise: if it has a tool word, as on a lathe whose `T` word turns the
   turret.

A line whose tool equals the tool of the last load before it does not load,
so `M6` again with the same tool is not a load, nor is `T0102` after `T0101`
with two offset digits; a line whose tool is none always loads. A dialect
without a tool address has no tool, and its lines load only by rule 1. A tool
change that a call makes, such as a macro whose code the dialect does not give
the effect `tool-change`, is not seen. nctab has no such function, so S-3.5
has no reference.

## 4. Cost

**S-4.1** Every query is one pass over its lines. A line that cannot match (its
content lacks the literal's first letter in either case, or the address letter)
is skipped without reading its tokens; so, for tool loads, is a line that lacks
the tool address and the address of every `tool-change` code. Results are
produced lazily, and nothing is allocated per line or per match; the program
index keeps one entry per program start.
