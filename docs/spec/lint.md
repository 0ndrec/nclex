# Lint specification

Status: **draft** (feature `lint`, which enables `sim`). The reference is
nctab 0.2.1 (`check/rules.py`, `check/model.py`); every difference from it is
listed in section 6 and, once implemented, in
[compatibility with nctab](../compatibility.md).

Lint reads a program once and reports what a control would refuse or what is
probably a mistake: a block that gives an arc both `R` and `I J K`, a cut
before the spindle starts, a program that never ends. It never changes the
program and never executes it: what it cannot judge from the modal state
([state specification](state.md)) it leaves alone.

## 1. Dialect data

**N-1.1 Code dictionary.** A dialect has a dictionary of the G codes and one of
the M codes the control knows, each code with a short description
(`G00` → "Rapid positioning"). A code is a decimal value: `G0`, `G00` and
`G0.0` are the same code, `G54.1` is another. Either dictionary may be empty;
when both are, the dialect has no dictionary and `unknown-code` (N-3.3) is off.
The built-in dialects carry the dictionaries of nctab's profiles.

**N-1.2 Tool change.** A dialect says whether a tool is changed by `M6` after a
`T` word (the built-in milling dialects and `generic-iso`) or selected by the
`T` word alone (`fanuc-turn`, where `T0101` selects a tool and its offset).

**N-1.3 File form.** With the `serde` feature the file keys are nctab's:
`gcodes` and `mcodes`, tables from a code (`"G00"`, `"M30"`, `"G54.1"`) to its
description, and `toolchange_patterns`, a list of strings in which a pattern
containing `M06` (in any case) means a tool change by `M6`. A key that is not a
code of its table's address (`gcodes = { M3 = "…" }`, `"G1X"`) is refused with
the key in the message. A dialect is written with its dictionaries in code
order, each code as `G` or `M` and its value with at least two integer digits
(`G00`, `G54.1`), so that it reads back as the same dictionary;
`toolchange_patterns` is written as `["T{num}", "M06"]` or `["T{num}"]`.
Without the keys a dialect has no dictionary and changes tools by `M6`. The
radius tolerance (N-1.4) has the key `radius_tolerance`, which nctab does not
have, in the form of `arc_tolerance` (M-1.4): a number or a string of a
decimal, at least 0, written back as a string; without the key it is 0.001.

**N-1.4 Radius tolerance.** A dialect has a radius tolerance `r_t`, a decimal
of at least 0 in program units: how much the radius of an `I J K` arc at its
end point may differ from its radius at its start point (N-5.1, step 8), as a
control accepts centres that CAM output rounded. The built-in dialects have
`r_t = 0.001`, nctab's default. It sits next to the arc tolerance (M-1.5): both
describe what the control accepts, and the per-unit tolerances planned in the
[roadmap](../roadmap.md) cover both.

## 2. Diagnostics and the walk

**N-2.1 Diagnostic.** A diagnostic has a line (an index into the program, or
none for a finding about the whole program), a severity (error, warning or
info, in that order of rank), a code (a stable kebab-case identifier) and a
message (English text, for people; programs read the code).

**N-2.2 One pass.** Lint walks the states of the program in order
(M-3.1) and shows each rule the line and its state. After the last line every
rule is shown the last line and its state once more, as the end of the program,
or nothing for a program without lines. A rule may declare that it has seen
enough; it is then shown no more lines, but still the end.

**N-2.3 Order.** The diagnostics of a program are sorted by line, whole-program
findings first; then by rank of severity; then by code, as bytes. Diagnostics
equal in all three keep the order in which their rule reported them.

**N-2.4 Selection.** By default every built-in rule runs. The caller may choose
the codes to report; a rule none of whose codes is chosen does not run, and a
rule with several codes (N-4) reports only the chosen ones.

**N-2.5 Summary.** A lint result gives its diagnostics and the number of
errors, warnings and infos. A program is *clean* when it has no errors.

**N-2.6 Serialised form.** With the `serde` feature a diagnostic, together with
its program, serialises to nctab's fields: `line` (the index plus 1, or 0 for
the whole program), `severity` (`"error"`, `"warning"` or `"info"`), `code`,
`message`, `block` (the block number of the line (L-6.1), or null) and `text`
(the text of the line without its terminator; `""` for the whole program).

**N-2.7 Cost.** Lint is one walk (M-3.4). It allocates nothing per line except
for the diagnostics it reports, keeps only the rules' own fixed-size state, and
takes at most twice the time of the walk alone on the benchmark programs.

## 3. Lines and blocks

Words are those of L-6 (block-number words excluded). A word *has the code* `n`
when its address is the given one and its value is a number equal to `n`
(`G41`, `G041`, `G41.0`). *Has a word* means has a word with that address,
whatever its value.

**N-3.1 `ParseIssues`.** Every diagnostic of the lexer on a line
([lexical § 7](lexical.md#7-diagnostics)) is reported on that line, in the
order of the tokens:

| Code | Severity | Message |
|---|---|---|
| `unclosed-comment` | error | `unclosed '(' comment` |
| `word-no-value` | error | `address «t» without a numeric value` |
| `bad-macro` | error | `'#' not followed by a variable number` |
| `unexpected-char` | warning | `unexpected character «c»` |
| `number-out-of-range` | warning | `number «t» is out of range` |

`«t»` is the token's text and `«c»` its character, each quoted as Python's
`repr` quotes a string: in single quotes, or in double quotes when it contains
`'` and no `"`; with `\\`, `\n`, `\r`, `\t`, `\xNN` for other control
characters below U+0100 and `\uNNNN` for other control characters. The lexer's
own severity of these diagnostics (all warnings) describes tokens and does not
change.

**N-3.2 `DuplicateAddress`.** A line with two or more words of one address
other than `G` and `M` (`X1. X2.`) gets an error `duplicate-address` per such
address, in the order of the address's first word: `address X appears 2 times`
(the address in upper case and the count).

**N-3.3 `UnknownCode`.** When the dialect has a dictionary (N-1.1), each `G`
or `M` word with a number that is not in the non-empty dictionary of its
address gets a warning `unknown-code`: `g77 is not in profile fanuc-mill` (the
word's text and the dialect's name). A word with an expression, and an address
whose dictionary is empty, are not judged.

## 4. Modal rules

The state of a line is its state of M-2.3, with that line's words applied; the
*last* line is the last line of the program.

**N-4.1 `CompWithoutOffset`.** A line that has the code `G41` or `G42`, has no
radius-offset word (M-1.2) and whose state has no radius offset gets a warning
`comp-without-offset`: `cutter compensation without a D word` (the dialect's
address).

**N-4.2 `LengthCompWithoutOffset`.** A line that has the code `G43` or `G44`
and no length-offset word gets a warning `length-comp-without-offset`:
`G43/G44 without an H word` (the dialect's address).

**N-4.3 `CuttingWithoutSpindle`.** The first motion line (M-2.7) whose motion
mode is not rapid decides, and the rule is then done: if the spindle of its
state is stopped, a warning `cutting-without-spindle`: `feed move before
M03/M04 starts the spindle`.

**N-4.4 `SpeedWithoutSpindle`.** A line that has a speed word, whose state's
spindle is stopped and that has neither the code `M3` nor `M4` gets an info
`speed-without-spindle`: `S word without M03/M04 on the block` (the dialect's
speed address).

**N-4.5 `IncrementalNotRestored`.** If the state of the last line is
incremental, the last line gets a warning `incremental-not-restored`:
`program ends in G91 (G90 is never restored)`, with the dialect's incremental
and absolute codes as its file form writes them (M-1.4).

**N-4.6 `FeedMissing`.** The first motion line whose motion mode is linear or
an arc decides, and the rule is then done: if its state has no feed, an error
`feed-missing`: `feed move with no F word in effect`.

**N-4.7 `ToolNotChanged`.** Only when the dialect changes tools by `M6`
(N-1.2). Lines are taken in order, with at most one pending line:

1. a line that has the code `M6` clears the pending line;
2. otherwise a line that has a tool word becomes the pending line, replacing
   any other;
3. otherwise a motion line, while a line is pending, reports an info
   `tool-not-changed` on the pending line: `T word without M06 before the next
   motion`, and clears it.

A line still pending at the end is not reported.

**N-4.8 `MissingProgramEnd`.** If no line has the code `M2` or `M30` (skipped
blocks included), a whole-program warning `missing-program-end`: `no M02 or M30
in the program`.

**N-4.9 `MissingDelimiter`.** If the dialect has program delimiters and no
header line (L-6.3) contains the first of them in its text, a whole-program
warning `missing-delimiter`: `program has no % delimiter line` (that
delimiter); an empty program gets it.

**N-4.10 `CycleWithoutCancel`.** If the motion mode of the last line's state is
a canned cycle, the last line gets a warning `cycle-without-cancel`: `canned
cycle G81 is never cancelled by G80` (the cycle's code).

## 5. Arcs

**N-5.1 Arc lines.** `ArcProblems` judges every line of kind motion whose
state's motion mode is an arc. Its plane axes `u`, `v` and centre words are
those of M-4.4; `R` is the first word with address `R`, and each centre word the
first word of its address. At most one diagnostic per line, the first that
applies:

1. `R` and a centre word: error `arc-r-and-ijk`, `arc gives both R and I/J/K`.
2. Neither: error `arc-no-center`, `arc has neither R nor I/J/K`.
3. The start or end of `u` or `v` is unknown: nothing more.
4. `R` without a number (an expression, or out of range): nothing more.
5. `R` with start and end equal in `u` and `v`: error `arc-r-full-circle`,
   `R cannot describe a full circle; use I/J/K`.
6. `R` for which M-4.5 finds no centre in its steps 3 and 4, with the dialect's
   arc tolerance (M-1.5): error `arc-r-too-small`, `chord is longer than 2*R5.`
   (the `R` word's text).
7. A centre word without a number: nothing more.
8. Otherwise the centre comes from the centre words as in M-4.6 (a missing word
   is 0; a sum that does not fit a decimal: nothing more). With `r₀` the
   distance from the start to the centre and `r₁` from the end, if
   `|r₀ − r₁| > r_t` (N-1.4), compared exactly, an error `arc-radius-mismatch`:
   `start and end radii differ by 0.0123`, the exact difference rounded to 4
   decimals, ties to even.

## 6. Differences from nctab

**N-6.1 Range.** Values out of range (M-5.1) are not numbers: such a `G` or `M`
word is not judged by N-3.3, and such an `R` or centre word ends N-5.1.

**N-6.2 `R` with an expression.** nctab goes on to step 8 with both centre
words missing, takes the start point as the centre and may report
`arc-radius-mismatch`; nclex stops at step 4.

**N-6.3 Arc tolerance.** nctab has none: with the built-in tolerance 0.002 an
`R` arc whose half chord exceeds `|R|` by up to 0.002 is not `arc-r-too-small`
in nclex (M-5.5). With a tolerance of 0 the result is nctab's.

**N-6.4 Exact radii.** nctab takes both radii with `Decimal.sqrt` (28
significant digits), subtracts and rounds; nclex compares and rounds the exact
difference. They differ only when the difference lies within 28 significant
digits of `r_t` or of a rounding boundary of the message.

**N-6.5 Dictionaries by value.** nctab looks a code up by its text (`G01`, `G1`,
`G54.1`); nclex by its value, so a key `G54.10` or `g1` finds `G54.1` and `G1`.

**N-6.6 Quoting.** For a character beyond ASCII, nctab's `repr` escapes the
characters Python does not print (format characters, separators, unassigned
ones); nclex escapes only control characters.

**N-6.7 Radius tolerance.** In nctab the radius tolerance is an option of the
check (`--arc-tolerance`, default 0.001); in nclex it is the dialect's
(N-1.4), with the same default.

**N-6.8 Block numbers.** As M-5.4: nctab leaves out words with address `N`,
nclex the dialect's block-number words.

## 7. Rules beyond nctab

Specified in their own steps of milestone M4 ([roadmap](../roadmap.md)), each
with its own codes, before they are written: two G codes of one modal group in a
block, two G codes that both take axis words, words a code does not accept, an
arc without a plane axis, an `I J K` arc that is a spiral by an absolute and a
relative tolerance, a zero-radius arc. They are built-in rules and run by
default (N-2.4), so lint finds more than nctab; a caller that wants nctab's
findings only, as nctab on nclex (M7), chooses nctab's codes.
