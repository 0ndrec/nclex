# Statistics specification

Status: **normative from M6**. Statistics sum up the lines of a
[`Program`](program.md) in one pass, as plain values: lines by kind and by
terminator, the codes used, the tools, the range of feeds and speeds, and the
words these leave out; with the modal state (feature `state`), the extent of each
axis, the path lengths, and the motion lines in each of the units and feed
modes.

## 1. Lines

**T-1.1 One pass.** `statistics(lines)` reads the lines that an iterator of
program lines yields (S-1.1), once and in order. `Statistics::new()`, then
`add(line)` for each line, gives the same value, so that a caller who walks a
program for another reason gathers statistics in the same walk. The statistics
of no lines are zero and empty.

**T-1.2 Lines by kind.** The number of lines of each kind (L-6.3), and the
number of lines.

**T-1.3 Lines by terminator.** The number of lines whose terminator (L-1.1) is
`\n`, `\r\n` or `\r`, and the number without one: at most the last line of a
source.

## 2. Words

Words are `Word` tokens (L-4.8, L-4.9), so text in a comment holds none. Every
line counts, a skipped line (L-6.2) included.

**T-2.1 Codes.** A `G` or `M` word whose value is a number uses the code with
that address and value. Codes compare by value (L-5.3): `G1`, `G01` and `G1.0`
use one code, given without trailing zeros in its fraction (`1`, `54.1`). The
statistics give each code used and its number of uses, by address (`G` before
`M`) and then by value. A word whose value is an expression (`G#1`), or a
number that does not fit (L-5.2), uses none.

**T-2.2 Tools.** A word with the dialect's tool address (M-1.2) whose value is
an integer names that tool; with tool offset digits (D-1.8), the value from 0
without them, so `T0303` and `T0304` name tool 3, and a negative value names
none. The statistics give each tool named once, in the
order of the first word that names it. A tool word with a fraction or an
expression names none.

**T-2.3 Feeds and speeds.** The least and the greatest value of the words with
the dialect's feed address (M-1.2) whose value is a number, and the same for
its speed address; none without such a word. Of two words with equal values,
the earlier one's value is kept, as written. The values are those of the
words: they are compared as numbers whatever the feed mode, the speed mode,
the units or the other words of their lines, except that a speed word on a
line with a code that has the effect `speed-limit` (D-1.4) is a limit, not a
speed: neither this range nor T-2.4 counts it.

**T-2.4 Words left out.** The number of words that T-2.1 to T-2.3 leave out,
for codes, tools, feeds and speeds apart: `G` and `M` words that use no code,
tool words that name no tool, and feed and speed words whose value is not a
number. Where a program writes these words with expressions (`F#1`), its codes,
tools and ranges are those of part of its words; these numbers say how many
words are left out.

**T-2.5 Cost.** The statistics keep one entry per code used and per tool
named, and allocate nothing else.

## 3. Motion (feature `state`)

**T-3.1 One walk.** `motion_statistics(program, digits)` walks the states of
the program once (M-3.1). `MotionStatistics::new(digits)`, then
`add(line, state)` for each line with its state, gives the same value.

**T-3.2 Extents.** For each axis, the least and the greatest of its known
positions at the end of a line (M-2.6), the earlier one kept of two equal
values; none for an axis whose position is never known. These are the ends of
lines, not the envelope of the path: an arc can pass outside the extent of its
ends. Positions are not converted between units: in a program that changes
units, positions in both are compared as numbers.

**T-3.3 Path lengths.** The path lengths of the lines (M-4.9), each length
rounded to `digits` fraction digits (M-4.1).

**T-3.4 Units, feed modes and speed modes.** The number of motion lines
(M-2.7) in each of the units, and the number of motion lines whose motion is
linear, an arc or a canned cycle in each feed mode and in each speed mode
(M-2.1). The path lengths add lengths in the units of their lines (M-4.9),
the extents compare positions as written (T-3.2), and the ranges of feeds and
speeds compare values whatever the mode (T-2.3): where a program has motion
lines in both units, or such lines in both feed modes or both speed modes,
these numbers show that its totals, extents or ranges mix the two.

**T-3.5 Cost.** Motion statistics are a fixed-size value; adding a line
allocates nothing.
