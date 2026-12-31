# Lint specification

Status: **draft** (feature `lint`, which enables `state`). The reference is
nctab 0.2.1 (`check/rules.py`, `check/model.py`); every difference from it is
listed in section 6 and, once implemented, in
[compatibility with nctab](../compatibility.md).

Lint reads a program once and reports what a control would refuse or what is
probably a mistake: a block that gives an arc both `R` and `I J K`, a cut
before the spindle starts, a program that never ends. It never changes the
program and never executes it: what it cannot judge from the modal state
([state specification](state.md)) it leaves alone.

## 1. Dialect data

The fields lint reads are part of the dialect, specified with the others in
the [dialect specification](dialect.md):

**N-1.1 Code dictionary.** The codes a dialect knows and which of its tables
are complete (D-1.3). A code is a decimal value: `G0`, `G00` and `G0.0` are
the same code, `G54.1` is another.

**N-1.2 Tool change.** A dialect changes tools by a code when one of its codes
has the effect `tool-change` (D-1.4): `M6`, after a `T` word, in the built-in
milling dialects and `generic-iso`. In `fanuc-turn` no code has it: the `T`
word alone selects a tool and its offset (`T0101`).

**N-1.3 File form.** The keys `codes`, `complete_codes`,
`radius_tolerance_mm` and `radius_tolerance_inch` of D-3; nctab's `gcodes`,
`mcodes` and `toolchange_patterns` are read by the adapter (D-6).

**N-1.4 Radius tolerance.** A dialect has a radius tolerance `r_t` for each
unit system, a decimal of at least 0 in those units: how much the radius of an
`I J K` arc at its end point may differ from its radius at its start point in
a line in those units (N-5.1, step 8), as a control accepts centres that CAM
output rounded. The built-in dialects have `r_t = 0.003` in millimetres and
`r_t = 0.0003` in inches, which cover end points and centres rounded to 3
decimals in millimetres and to 4 in inches. Each written value is within half
a step of the last decimal of the true one. With centres as offsets from the
start point (M-1.3), the start radius is the length of the offsets, so it
moves by at most `√2/2` steps, and the end radius depends on the end point,
the start point and the offsets, so by at most `3√2/2`; with absolute centres
each radius depends on two points, `√2` each. Either way the difference moves
by at most `2√2`, under 2.83 steps. Programs in inches
are written with one decimal more than in millimetres, 4 against 3, so each
built-in tolerance in inches is the one in millimetres with one decimal more,
as for the arc tolerance (M-1.5), which sits next to it: both describe what
the control accepts.

**N-1.5 Codes by their effects.** Rules know a code by its effects (D-1.4),
never by its number. The *codes of* an effect are the codes of the dialect
that have it, `G` before `M`, each in increasing value; the *first* is the
first of them. A message writes a code as its address and its value with at
least two integer digits (`M03`, `G80`, `G05.1`). A rule that asks the program for an
effect no code of the dialect has does not run (N-4.3, N-4.4, N-4.7, N-4.8):
it would report what no program can avoid.

## 2. Diagnostics and the walk

**N-2.1 Diagnostic.** A diagnostic has a line (an index into the program, or
none for a finding about the whole program), a severity (error, warning or
info, in that order of rank: the severities of the lexer's diagnostics,
[lexical § 7](lexical.md#7-diagnostics)), a code (a stable kebab-case identifier), a
category (N-2.8) and a message (English text, for people; programs read the
code).

**N-2.2 One pass.** Lint walks the states of the program in order
(M-3.1) and shows each rule the line and its state. After the last line every
rule is shown the last line and its state once more, as the end of the program
(a program has at least one line, P-2.1). A rule may declare that it has seen
enough; it is then shown no more lines, but still the end.

**N-2.3 Order.** The diagnostics of a program are sorted by line, whole-program
findings first; then by rank of severity; then by code, as bytes. Diagnostics
equal in all three keep the order in which their rule reported them.

**N-2.4 Selection.** By default every built-in rule runs. The caller may choose
the codes to report; a rule none of whose codes is chosen does not run, and a
rule with several codes (N-3.1, N-5.1) reports only the chosen ones. The caller
may also choose categories (N-2.8); a rule whose category is not chosen does
not run. With both choices, a diagnostic is reported when its code and its
category are both chosen. A later choice of codes replaces an earlier one, and
so does a later choice of categories.

**N-2.5 Summary.** A lint result gives its diagnostics and the number of
errors, warnings and infos. A program is *clean* when it has no errors.

**N-2.6 Serialised form.** With the `serde` feature a diagnostic, together with
its program, serialises to nctab's fields: `line` (the index plus 1, or 0 for
the whole program), `severity` (`"error"`, `"warning"` or `"info"`), `code`,
`message`, `block` (the block number of the line (L-6.1), or null) and `text`
(the text of the line without its terminator; `""` for the whole program), in
that order. A diagnostic serialised with a program that does not have its line
gets the line number, a null `block` and `""`.

**N-2.7 Cost.** Lint is one walk (M-3.4). It allocates nothing per line except
for the diagnostics it reports, keeps only the rules' own fixed-size state, and
takes at most 2.5 times the time of the walk alone on the benchmark programs.
Arcs are judged by exact arithmetic (N-5.1), which costs more than floating
point would; the bound leaves room for it. The rules read a line's words from
the walk's own pass over its tokens, not from passes of their own. The
benchmark programs are those of `tests/lint_cost.rs`, measured in one process
in a build with the default release profile; there each built-in rule alone
also stays within its budget, a share of the walk, so that no rule hides work
per line behind the total.

**N-2.8 Categories.** Every rule has one category, and every code it reports
has that category: a diagnostic has the category of its rule. There are three
categories, in this order, and no others:

- **syntax**: how a line is written: what the lexer finds (N-3.1) and the
  written form of a word;
- **structure**: what the words of one block mean together, and which blocks
  the program has, from the dialect's data (codes and their effects,
  addresses, program delimiters), without the modal state;
- **modal**: the modal state of lines (M-2), positions and arcs included.

A rule's category is the last of these whose data it needs: a rule that reads
the modal state is *modal*, also when it reads the words of a block as well. A
check that needs more than the modal state, such as machine coordinates or the
time a move takes, is not a rule of nclex (see the non-goals in
[goals](../goals.md#non-goals)). A category's name is its word in lower case:
`syntax`, `structure`, `modal`. The built-in codes have these categories:

| Category | Codes |
|---|---|
| syntax | `unclosed-comment`, `word-no-value`, `bad-macro`, `unexpected-char`, `number-out-of-range` (N-3.1), `number-without-point` (N-7.5) |
| structure | `duplicate-address` (N-3.2), `unknown-code` (N-3.3), `length-comp-without-offset` (N-4.2), `missing-program-end` (N-4.8), `missing-delimiter` (N-4.9), `modal-group-conflict` (N-7.1), `axis-words-conflict` (N-7.2), `too-many-m-codes` (N-7.4) |
| modal | `comp-without-offset` (N-4.1), `cutting-without-spindle` (N-4.3), `speed-without-spindle` (N-4.4), `incremental-not-restored` (N-4.5), `feed-missing` (N-4.6), `tool-not-changed` (N-4.7), `cycle-without-cancel` (N-4.10), the five codes of `ArcProblems` (N-5.1), `arc-zero-radius` (N-7.3) and `clamped-axis-moves` (N-7.6) |

The sections of this specification follow where the rules come from (nctab's
rules in sections 3 to 5, nclex's own in section 7); they do not give the
categories. The serialised form (N-2.6) keeps nctab's fields: the category
follows from the code.

## 3. Lines and blocks

Words are those of L-6 (block-number words excluded). A word *has the code* `n`
when its address is the given one and its value is a number equal to `n`
(`G41`, `G041`, `G41.0`). A line *has an effect* when one of its `G` or `M`
words has a code whose effects (D-1.3) include it. *Has a word* means has a
word with that address, whatever its value.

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

**N-3.3 `UnknownCode`.** Each `G` or `M` word with a number, whose address
has a complete table (N-1.1) that does not know the code, gets a warning
`unknown-code`: `g77 is not in profile fanuc-mill` (the word's text and the
dialect's name). A word with an expression, and an address whose table is not
complete, are not judged.

## 4. Modal rules

The state of a line is its state of M-2.3, with that line's words applied; the
*last* line is the last line of the program.

A rule that reads a word role (M-1.2) is done when the dialect has no address
for it: the control takes that value some other way, as a Fanuc lathe takes
its offset number from the `T` word.

**N-4.1 `CompWithoutOffset`.** Only when the dialect has a radius-offset
address. A line that has the effect `comp-left` or `comp-right`, has no
radius-offset word (M-1.2) and whose state has no radius offset gets a warning
`comp-without-offset`: `cutter compensation without a D word` (the dialect's
address).

**N-4.2 `LengthCompWithoutOffset`.** Only when the dialect has a
length-offset address. A line that has the effect `length-comp-positive` or
`length-comp-negative` and no length-offset word gets a warning `length-comp-without-offset`: `G43/G44 without an H word` (the
first code of each of the two effects, those the dialect has, joined by `/`;
the dialect's address).

**N-4.3 `CuttingWithoutSpindle`.** Only when the dialect has a code of
`spindle-cw` or `spindle-ccw`. The first motion line (M-2.7) whose motion
mode is not rapid decides, and the rule is then done: if the spindle of its
state is stopped, a warning `cutting-without-spindle`: `feed move before
M03/M04 starts the spindle` (the first code of each of the two effects, those
the dialect has, joined by `/`).

**N-4.4 `SpeedWithoutSpindle`.** Only when the dialect has a speed address
and a code of `spindle-cw` or `spindle-ccw`. A line that has a speed word and
no code of `speed-limit` (its speed word is a limit, as in `G50 S3000`), whose state's
spindle is stopped and that has neither effect gets an info
`speed-without-spindle`: `S word without M03/M04 on the block` (the dialect's
speed address; the codes as in N-4.3).

**N-4.5 `IncrementalNotRestored`.** If the state of the last line is
incremental, the last line gets a warning `incremental-not-restored`:
`program ends in G91 (G90 is never restored)`, with the lowest G code of the
dialect that has the effect `incremental`, and the lowest that has `absolute`,
each written as `G` and its value with at least two integer digits; when no
code has `absolute`, the message ends `(no code restores absolute)`.

**N-4.6 `FeedMissing`.** Only when the dialect has a feed address. The first
motion line whose motion mode is linear or an arc decides, and the rule is
then done: if no feed word is in effect, an error `feed-missing`: `feed move
with no F word in effect` (the dialect's address). A feed word is in effect
when that line, or a line before it, has one, whatever its value; the words of
lines without effect (M-2.4) do not count. After `F#1` the feed is unknown
(M-2.5), not missing.

**N-4.7 `ToolNotChanged`.** Only when the dialect has a tool address and a
code of `tool-change` (N-1.2). Lines are taken in order, with at most one pending
line:

1. a line that has the effect `tool-change` clears the pending line;
2. otherwise a line that has a tool word becomes the pending line, replacing
   any other;
3. otherwise a motion line, while a line is pending, reports an info
   `tool-not-changed` on the pending line: `T word without M06 before the next
   motion` (the dialect's tool address and the first code of `tool-change`),
   and clears it.

A line still pending at the end is not reported.

**N-4.8 `MissingProgramEnd`.** Only when the dialect has a code of
`program-end`. If no line has that effect (skipped blocks included), a
whole-program warning `missing-program-end`: `no M02 or M30 in the program`
(the codes of `program-end`, the last two joined by ` or ` and any before
them by `, `).

**N-4.9 `MissingDelimiter`.** If the dialect has program delimiters and no
header line (L-6.3) contains the first of them in its text, a whole-program
warning `missing-delimiter`: `program has no % delimiter line` (that
delimiter); an empty program gets it. The delimiters are a set of characters
(D-1.1); the first is the lowest.

**N-4.10 `CycleWithoutCancel`.** If the motion mode of the last line's state is
a canned cycle, the last line gets a warning `cycle-without-cancel`: `canned
cycle G81 is never cancelled by G80` (the cycle's code and the first code of
`cancel-cycle`); when the dialect has no code of `cancel-cycle`, the message
ends `is never cancelled (no code cancels it)`.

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
   arc tolerance for the line's units (M-1.5): error `arc-r-too-small`,
   `chord is longer than 2*R5.`
   (the `R` word's text).
7. A centre word without a number: nothing more.
8. Otherwise the centre comes from the centre words as in M-4.6 (a missing word
   is 0; a sum that does not fit a decimal: nothing more). With `r₀` the
   distance from the start to the centre and `r₁` from the end, if
   `|r₀ − r₁| > r_t`, the radius tolerance for the line's units (N-1.4),
   compared exactly, an error `arc-radius-mismatch`:
   `start and end radii differ by 0.0123, more than the tolerance 0.003`:
   the exact difference rounded, ties to even, to one decimal more than
   `r_t` is written with, at least 4 and at most 12, then `r_t` as the dialect
   holds it.

## 6. Differences from nctab

**N-6.1 Range.** Values out of range (M-5.1) are not numbers: such a `G` or `M`
word is not judged by N-3.3, and such an `R` or centre word ends N-5.1.

**N-6.2 `R` with an expression.** nctab goes on to step 8 with both centre
words missing, takes the start point as the centre and may report
`arc-radius-mismatch`; nclex stops at step 4.

**N-6.3 Arc tolerance.** nctab has none: with the built-in tolerances an `R`
arc whose half chord exceeds `|R|` by up to 0.002 mm or 0.0002 in is not
`arc-r-too-small` in nclex (M-5.5). With a tolerance of 0 the result is
nctab's.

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
check (`--arc-tolerance`, default 0.001), one value whatever the units; in
nclex it is the dialect's for each unit system (N-1.4): 0.003 in millimetres
and 0.0003 in inches built in. nctab's message rounds the difference to 4
decimals and names no tolerance; nclex's (N-5.1, step 8) has as many decimals
as the tolerance needs and names it. The differential test gives both units
nctab's 0.001, and compares the message up to the tolerance it names.

**N-6.9 Codes with effects.** As D-7.2: a code with an effect is known, so
nclex gives no `unknown-code` for it where nctab's dictionary leaves it out.

**N-6.8 Block numbers.** As M-5.4: nctab leaves out words with address `N`,
nclex the dialect's block-number words.

**N-6.10 First delimiter.** nctab's N-4.9 takes the first delimiter in its
profile's list, nclex the lowest character of the set. They differ only for a
dialect with more than one delimiter; the built-in dialects have one.

**N-6.11 Codes by their effects.** nctab reads `G41`, `G42`, `G43`, `G44`,
`M3`, `M4`, `M6`, `M2`, `M30` and `G80` by their numbers; nclex by their
effects (N-1.5). Under the adapter's dialects, which give these codes these
effects (D-6.2), the two agree.

**N-6.12 Feeds with an expression.** nctab gives `feed-missing` when its state
has no feed, so also where every feed word so far has an expression (`F#1`,
then `G1 X1`); nclex does not, as a feed word is in effect (N-4.6).

## 7. Rules beyond nctab

Specified in their own steps of the [roadmap](../roadmap.md), each with its own
codes, before they are written. They are built-in rules and run by default
(N-2.4), so lint finds more than nctab; a caller that wants nctab's findings
only, as nctab would on nclex, chooses nctab's codes.

**N-7.1 `ModalGroupConflict`.** Two `G` words of a line that have different
codes, whose effects (D-1.4) include two different effects of one group, get
a warning `modal-group-conflict` on the line: `G0 and G1 are both in modal
group motion` (the two words' texts and the group's name from D-1.4). The
state takes the later word (M-2.5), but controls differ: some take the later
word too, others refuse the block. One diagnostic per group, for its first
two words with different effects, in the order of the second word.

A word has its code's effects when it has the code (§ 3) and the dialect
gives the code effects (M-1.1). `cancel-cycle` conflicts with nothing:
controls cancel the cycle and then take the motion beside it (`G80 G0 Z50`).
The same code twice (`G1 G01`), and two codes with the same effect
(`G28 G30`, both `reference-return`), are no conflict.

**N-7.2 `AxisWordsConflict`.** A line with an axis word (L-6.3) and two `G`
words, one whose effects include a motion other than `rapid` and
`cancel-cycle` and another whose effects include an effect of the axis-words
group (`reference-return`, `no-move`, `call`, `set-position`), gets a warning
`axis-words-conflict`: `G1 and G28 both take the axis words`. Both codes take
the line's axis words: the state gives them to the code of the axis-words
group (M-2.6) and keeps the motion mode, while controls differ in which code
takes them, and at which feed a move goes. A rapid beside such a code is no
conflict: posts write `G91 G0 G28 Z0` to set the motion mode, and the return
is at rapid either way.
The words are the first word that pairs so with an earlier word, and that
earlier word, in the order of the line. One diagnostic per line; words have
effects as in N-7.1.

An arc on a line without an axis of its plane needs no rule of its own: with
centre words it is a full circle, which controls accept, and without them it is
`arc-no-center` or, with `R`, `arc-r-full-circle` (N-5.1).

**N-7.3 `ZeroRadiusArc`.** An arc line of N-5.1 whose centre comes from its
centre words, as in step 8 (no `R` word, a centre word of its plane, the start
and end of `u` and `v` known, each centre word of the plane with a number, and
a centre that fits), gets a warning `arc-zero-radius`: `arc has zero radius`,
when its centre is its start point or its end point in `u` and `v`, compared
exactly, and its radii `r₀` and `r₁` differ by at most `r_t` (step 8). The arc
describes no circle in its plane, which most likely means centre words left at
zero by mistake: `G2 X10 Y0 I0 J0` from the point X10 Y0. Step 8 lets it
through, as its radii agree, and so do the rules of NIST RS274NGC for an arc
with centre words (section 3.5.3.2), which judge such an arc by its radii only;
hence a warning, not an error. An `R` arc cannot have a zero radius that N-5.1
lets through: with start and end equal it is `arc-r-full-circle`, and
otherwise `R0` is `arc-r-too-small`. When the radii differ by more than `r_t`,
the line is `arc-radius-mismatch` (N-5.1) and not `arc-zero-radius`, so a line
has at most one of the two.

**N-7.4 `TooManyMCodes`.** A line with more words of address `M` than the
dialect's M codes per block (D-1.5), whatever their values, gets an error
`too-many-m-codes`: `5 M codes in a block; generic-iso allows at most 4` (the
number of `M` words, the dialect's name and its limit). The dialect gives the
most its control accepts, so a block with more is one the control refuses. A
dialect with no limit judges no line. Words in comments are not words (L-6).

**N-7.5 `ImpliedPoint`.** Each word whose address the dialect names for an
implied point (D-1.6), and whose value is a number other than zero written
without a decimal point, gets a warning `number-without-point`: `X10 has no
decimal point: fanuc-shop reads it in least input increments` (the word's text
and the dialect's name). The control takes `X10` for ten increments, not ten
millimetres or inches; it is a warning, as a program may mean that. Zero is
zero in any unit and is not judged, nor are expressions and numbers out of
range, block-number words and words in comments. One diagnostic per word, in
the order of the words. A dialect that names no address judges no word.

**N-7.6 `ClampedAxisMoves`.** Only when the dialect has a code of
`axis-clamp` (0.7.1). Motion lines (M-2.7) are judged, as path lengths
measure them (M-4.1): the axis words of a line with `no-move`, `call` or
`set-position` move no axis along a path. Each axis that is clamped in the
state of the line before it and in the line's own state (M-2.9), and that the
line moves, gets a warning `clamped-axis-moves`: `B moves while clamped; M11
unclamps it` (the axis and the first code of the dialect with `axis-unclamp`
for that axis, as N-4.3 writes codes; when there is none, the message ends
`while clamped (no code unclamps it)`). The line moves an axis when its position is
known at the start and the end of the line and they differ, or known at one
of them only, as for the axis reason of path lengths (M-4.2): a post-processor
that writes `B45.` on every line moves nothing while `B` stays at 45. One
diagnostic per axis, in the order of the dialect's axes.

A line that unclamps an axis and moves it is not reported, nor one that
clamps it and moves it: the control may run the line's `M` code before or
after its move, as its builder decides. A clamp is unknown at the start of a
program (M-2.2), so only a move after a clamp in the same program is
reported. The dialect has clamp effects only on a control on which the
program releases the brake itself (D-1.4), but what the control does with a
move of a clamped axis is its builder's: it may refuse the block, drive
against the brake, or release the brake by itself after all. nclex cannot
tell which, hence a warning, as for `number-without-point` (N-7.5).
