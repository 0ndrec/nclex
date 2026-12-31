# Modal state specification

Status: **normative** (feature `state` for sections 2–4). The reference is nctab 0.2.1
(`core/state.py`, `geom/arc.py`, `ops/path.py`); every difference from it is
listed in section 5 and in [compatibility with nctab](../compatibility.md).

The modal state answers, for any line of a program, "what is the control doing
here": which motion mode is active, in which plane, absolute or incremental,
with which tool, feed and spindle, and where the axes are. It is analysis only:
nothing here executes macros (see the non-goals in [goals](../goals.md)) or
models machine kinematics.

## 1. Dialect data

**M-1.1 Code effects.** A dialect maps G and M codes to effects. A code is a
decimal value, and one with a fraction (`G50.1`) has the effects the dialect
gives it like any other ([D-1.3](dialect.md)); nctab's table, below, has integers
only. The effects are:

| Effect | Built-in G codes | Built-in M codes |
|---|---|---|
| Motion: rapid, linear, arc clockwise, arc counter-clockwise | 0, 1, 2, 3 | |
| Motion: canned cycle (the code is kept) | 73, 74, 76, 81–89 | |
| Cancel canned cycle (no motion mode) | 80 | |
| Plane XY, ZX, YZ | 17, 18, 19 | |
| Distance mode absolute, incremental | 90, 91 | |
| Cutter compensation off, left, right | 40, 41, 42 | |
| Tool length compensation off, positive, negative | 49, 43, 44 | |
| Units inch, millimetre | 20, 21 | |
| Feed per minute, per revolution | 94, 95 | |
| Reference return (destination unknown) | 28, 30, 53 | |
| Spindle clockwise, counter-clockwise | | 3, 4 |
| Spindle stop | | 2, 5, 19, 30 |
| Coolant on, off | | 7, 8 on; 9 off |
| Tool change (changes no state) | | 6 |
| Program end (changes no state) | | 2, 30 |

This is the table nctab builds into its state walk and its rules; the nctab
adapter gives it to every profile, the tool change as the profile says
([D-6.2](dialect.md)). The built-in dialects hold it in their data (D-5.1),
with two differences: the length compensation codes only where the dialect
knows them, and no tool change in `fanuc-turn`; `generic-iso` follows its
sources from its revision 5 instead (no `G73`, `G74`, `G76`; `M6` also stops
the spindle, `M2` and `M30` also the coolant), and so does `fanuc-turn` for
its `G` codes, in FANUC's G code system A (`G90`, `G92`, `G94` turning cycles,
`G98` and `G99` the feed modes, no `G91`, `G95`, `G86`). A dialect can map
or unmap any code.
From 0.4 the effects are part of a dialect's code table ([D-1.3, D-1.4](dialect.md)),
and a code may have one effect of each group.
From 0.7 the axis-words group has three effects nctab has not, which tell
the axis words of a block that are not a move (M-2.6): no move, a call that
nclex does not follow, and setting the coordinates of the current position.
No code of M-1.1 has them, so nctab's profiles under the adapter have none;
the built-in dialects give them to the codes their sources describe so
(D-5.1). So does the speed group, also from 0.7, which tells what the speed
word of a block is (M-2.5): the spindle speed in revolutions per minute
(`speed-rpm`, `G97`), the surface speed that the control keeps by changing
the spindle speed (`speed-surface`, `G96`), or, in its block only, the
highest spindle speed allowed (`speed-limit`, `G50 S` on a Fanuc lathe).
From 0.7.1 the axis clamp group, which nctab does not have, tells that a
code clamps or unclamps its clamp axes ([D-1.3, D-1.4](dialect.md)), as a
brake holds a tilting table; no built-in dialect has it.

**M-1.2 Word addresses.** A dialect names the address of the tool number (`T`),
radius offset (`D`), length offset (`H`), feed (`F`) and spindle speed (`S`).
Each is an ASCII letter stored in upper case, or none when the control has no
such word: a Fanuc lathe has no offset words, as the `T` word gives the offset
number too. A role without an address keeps its value unknown (M-2.5). How
many of the lowest digits of a tool word are the offset number, if any, is
the dialect's tool offset digits ([D-1.8](dialect.md)).

**M-1.3 Arc centres.** A dialect says whether `I J K` are offsets from the arc's
start point (the built-in default, Fanuc) or absolute coordinates.

**M-1.4 File form.** *Removed.* The file form of 0.3, nctab's keys plus
`arc_tolerance`, was replaced in 0.4 by the [dialect specification](dialect.md)
(D-3, and D-6 for nctab's profiles) and is refused from 0.7 (D-3.6).

**M-1.5 Arc tolerance.** A dialect has an arc tolerance `t` for each unit
system, a decimal of at least 0 in those units: how far the half chord of an
arc given by `R` may exceed `|R|` (M-4.5) in a line in those units (M-2.1), as
a control accepts end points that CAM output rounded. The built-in dialects
have `t = 0.002` in millimetres and `t = 0.0002` in inches, which cover end
points rounded to 3 decimals in millimetres and to 4 in inches: rounding the
end points and `R` changes the excess by at most 1.21 steps of the last
decimal.
`t = 0` accepts no excess, as nctab.

## 2. State of a line

**M-2.1 Contents.** A state holds: the motion mode (none, one of the four
motions, or a canned cycle with its code); the plane; the distance mode; cutter
compensation; tool length compensation (off, positive or negative); units
(millimetres or inches); feed mode; speed mode (revolutions per minute or
surface speed); tool, radius offset and length offset (integers, each unknown
until set, and after a word whose value nclex cannot know, M-2.5); feed,
spindle speed and spindle speed limit (decimals, unknown in the same cases);
the spindle (clockwise, counter-clockwise, stopped); coolant (on or off); and,
for each axis of the dialect, the position at the start and at the end of the
line (a decimal, or unknown) and its clamp (clamped, unclamped, or unknown).

**M-2.2 Initial state.** Before the first line: no motion mode, the dialect's
default plane, default units and default feed mode ([D-1.1](dialect.md)),
absolute, cutter and length compensation off, speed in revolutions per
minute, tool and offsets unknown, feed, speed and speed limit unknown,
spindle stopped, coolant off, every position and every clamp unknown: nclex
cannot know whether a brake was engaged before the program. A control starts in
revolutions per minute: FANUC's lathes and machining centres start in `G97`
(handbook of the Series 0i-F, tables 3.1 and 3.2), and GOST 20999-83 has a
lathe start in `G97`. No
code is read for it: the lines before the first code that sets the plane, the
units or the feed mode are in the dialect's.

**M-2.3 State of a line.** The state of line `i` is the state of line `i − 1`
(the initial state for line 0) with the words of line `i` applied as follows. The
state is the one in effect *for* the line: a `G91` in a block makes that block's
own coordinates incremental (Fanuc semantics).

Lines are taken in the order of the text, each once. nclex does not follow a
subprogram call (`M98`, `M198`), a return (`M99`), a jump (`GOTO`, `IF`,
`WHILE`) or a repeat count: a subprogram in the same text is walked where it
is written, from the state of the line before it, and a program that calls
it shows its state as if the call were not there. Path lengths (M-4) count
what is written, once: the passes a multiple repetitive cycle such as
`G71` makes from its contour are not counted, and its contour blocks are
walked once, as written. A program whose path matters through calls or
cycles of that kind gets a lower bound.

**M-2.4 Lines without effect.** Blank, comment and header lines (L-6), and lines
with no word other than the block number, change nothing except that the start of
every axis becomes its end.

**M-2.5 Words, in order.** The words of the line, left to right, excluding the
block number:

- a `G` or `M` word whose value is a number applies its code's effects, if any
  (M-1.1); one with any other value (an expression, a number out of range) has
  none. So `G#1` leaves the modes as the codes written as
  numbers set them, whatever code the control reads there; the words written
  so are counted by [T-2.4](stats.md). A later word overrides an earlier one
  in the same group; so the line's effect of the axis-words group, if any, is
  that of its last word with one. A line without such a word, in a canned
  cycle whose code has an effect of the group, has that effect: the cycle's
  later lines read their axis words as its first line does. A line with *an
  unknown code* (M-2.6) does not take it from the cycle;
- a tool, radius-offset or length-offset word sets that number if its value is an
  integer, and makes it unknown otherwise (a fraction, an expression, a number
  out of range). With tool offset digits `n` ([D-1.8](dialect.md)), a tool
  word whose value is an integer from 0 sets the tool to the value without
  its lowest `n` digits and both offsets to those digits (`T0303` with 2:
  tool 3, offsets 3), and any other value makes all three unknown;
- a feed word sets the feed if its value is a number, and makes it unknown
  otherwise (an expression, a number out of range): the feed after `F#1`
  depends on the value of `#1`, which nclex does not evaluate, so the feed
  before it may no longer be in effect;
- a speed word is applied after the line's other words, to the speed, or to
  the speed limit if a code of the line has the effect `speed-limit`: it sets
  that one if its value is a number, and makes it unknown otherwise, as a feed
  word does the feed. The other one keeps its value, but a line that changes
  the speed mode and has no word for the speed makes the speed unknown: the
  spindle turns at a speed the program does not state;
- an axis word is collected for M-2.6;
- other words have no effect.

**M-2.6 Positions.** After all words are applied, every axis starts the line at
its previous end. Then, by the line's effect of the axis-words group (M-2.5),
the first that applies:

- `no-move`: no axis moves, whatever the axis words;
- `call`: no axis moves for the axis words, and every axis of the dialect ends
  the line unknown, as the macro, subprogram or cycle called may move it; the
  modes keep the values the line gives them. **Known limit:** the other words
  are read by M-2.5 here too, though a macro call passes them to the macro as
  arguments: after `G65 P9010 F300 S50 T5` the feed is 300, the speed 50 and
  the tool 5, and an `M` argument has its code's effect. The effect `call`
  cannot say otherwise, as the cycles that have it, such as a lathe's `G71`,
  do take their `F`, `S` and `T` words;
- *an unknown code* (from 0.7.4): when no code of the line has an effect of
  the axis-words group or sets a motion mode, and the line has a `G` word whose
  value is a number that is not a code of the dialect, whose table of `G` codes
  is complete ([D-1.3](dialect.md)), the axis of each collected word becomes
  unknown. Its words may be a move, a centre, a setting or arguments
  (`G100 X0 Y0`), and nclex does not guess. Such a line is one on which lint
  gives `unknown-code` ([N-3.3](lint.md)), and the remedy is the same: the
  dialect says what the code does. A code of the line that sets a motion mode
  takes the axis words, as in `G0 G54.1 P1 X5`. **Known limits:** the other
  axes, and every axis when the line has no axis word, keep their positions,
  though an unknown code may move them; and an unknown `M` code, which most
  often stands beside a move (`X10 M150`), or a `G` word with an expression
  (`G#1 X10`), changes nothing here;
- otherwise, for each collected axis word in order, a word of an incremental
  address ([D-1.7](dialect.md)) moving its axis:
  - with `reference-return`, the axis end becomes unknown;
  - if the value is not a number, it becomes unknown;
  - a word of an incremental address: the end is the previous end plus the
    value, or unknown if the previous end is unknown;
  - with `set-position`, and otherwise in absolute mode, the end is the value;
  - in incremental mode, the end is the previous end plus the value, or
    unknown if the previous end is unknown.

Axes without a word keep their position, except after a call.

**M-2.7 Moving line.** A line is a *motion line* if its kind is motion (L-6),
its state has a motion mode, and it has no effect `no-move`, `call` or
`set-position`: its axis words move no axis along a path. A line whose axis
words stand beside an unknown code (M-2.6) is one, as it may move them: its
length is unmeasured (M-4.1), not left out.

**M-2.8 Exactness.** Positions, feed and speed are exact decimals (G3); the sum
in incremental mode is exact.

**M-2.9 Clamps.** A code with the effect `axis-clamp` makes each of its clamp
axes ([D-1.3](dialect.md)) clamped, and one with `axis-unclamp` unclamped, in
the order of the line's words (M-2.5), so that of two such codes for one axis
the later decides. A line with the effect `call` then makes the clamp of every
axis unknown, as what it calls may clamp or unclamp. Nothing else changes a
clamp: a reference return, a tool change and the end of the program leave it
as it is.

## 3. Walking a program

**M-3.1 Walk.** The states of a program, or of a range of its lines, are produced
in order by applying M-2.3 line by line. A walk over lines `a..b` starts from the
state of line `a − 1`, which is computed first.

**M-3.2 Index.** A state index keeps snapshots: the state before line 0, and
states before later lines, taken as walks pass them. A walk takes a snapshot
before a line it applies, other than its first, when the line is `stride` or
more lines past the snapshot before it (stride 256 unless chosen otherwise, at
least 1); walks that start at line 0 therefore leave one every `stride` lines.
The state of line `i` is computed from the nearest snapshot at or before `i`
that the index trusts (M-3.3), by applying the lines from there; past the last
line there is no state.

**M-3.3 Edits.** Every snapshot after the first is *linked* to the snapshot
before it, or not: linked when its state is what applying the lines between the
two to that snapshot's state gives. The snapshots a walk takes are linked, and
the index trusts a snapshot when it and every snapshot before it are linked.
After an edit whose old lines `a..b` became the new lines `a..c` (P-5.4),
`update(change)` keeps the snapshots before lines up to `a`, forgets those
before lines after `a` and before `b`, and moves the others by `c − b` lines;
the first of the moved snapshots is no longer linked, and the others keep their
links. A walk that reaches a snapshot that is not linked compares states: if its
state is the snapshot's, value for value and with every decimal at the same
scale, the snapshot is linked again, so that the snapshots after an edit whose
effect has ended (a feed that a later line sets again) are kept; otherwise the
walk's state replaces the snapshot's, which is then linked, and the snapshot
after it is no longer linked. `invalidate(line)` forgets the snapshots after
`line`. A state asked for after any edits is the same as one computed by a fresh
walk, values and scales alike (checked by a property test over random edits).

**M-3.4 Cost.** A walk allocates nothing per line; a state is a fixed-size value.

**M-3.5 Program identity.** A program carries a stamp, a 64-bit number that a
new program and every edit take from a counter of the process, so that two
programs with the same stamp have the same source and dialect; a clone keeps its
stamp. An edit's change records the stamps before and after it. An index
remembers the stamp of the program it serves: asked for a state of a program
with another stamp (another program, or one edited without `update`), it first
forgets every snapshot; given by `update` a change that does not start from that
stamp (a change of a program with another stamp, one already given, or one after
an edit it was not told about), it forgets every snapshot too. An index
therefore never gives a state that a fresh walk of the program it is given would
not.

**M-3.6 Walks from the index.** `StateIndex::states_in(program, range)` gives the
walk of `states_in` (M-3.1), starting from the state the index gives for the
line before the range, rather than from line 0.

## 4. Geometry

Geometry is in the module `path` (feature `state`). It measures the length of each
motion line and sums them; it does not model acceleration or kinematics, so it is
not a cycle time.

**M-4.1 Measured lines and rounding.** Only motion lines (M-2.7) are measured.
The caller gives a number of decimals `d` (at most 18; a larger value counts as
18). Every length is rounded to `d` decimals, ties away from zero. A line that
cannot be measured gets one of the reasons of M-4.8 instead of a length.

**M-4.2 Deltas.** A line in a canned cycle is not measured (*cycle*). A line
in which an axis other than `X`, `Y` and `Z` moves is not measured (*axis*):
the axis turns, or moves beside one of the three, and its share of the
length depends on the machine's kinematics, which no dialect holds. An axis
moves when it is known at both ends with different values, or at only one
end. Otherwise, for each of the axes `X`, `Y`, `Z` that the dialect has, the
delta is end minus start: an axis unknown at both ends did not move and its
delta is 0; an axis known at only one end makes the line not measurable
(*position*). An axis the dialect lacks has delta 0.

**M-4.3 Straight moves.** The length of a rapid or linear line is
`√(Δx² + Δy² + Δz²)`, computed exactly and then rounded.

**M-4.4 Arc plane.** An arc lies in the plane of its state. The first and
second plane axes are `u` and `v`, and the third is the normal: XY has `u = X`,
`v = Y` and normal `Z`; ZX has `Z`, `X` and `Y`; YZ has `Y`, `Z` and `X`. The
centre words of `X`, `Y`, `Z` are `I`, `J`, `K`, so the centre words of the
plane are `I J` (XY), `K I` (ZX) and `J K` (YZ). The start and end of `u` and
`v` must be known (*position*).

**M-4.5 Centre from `R`.** When the first word with address `R` on the line has
a number, the centre comes from it. The values below are `f64`, each operation
is an IEEE 754 operation rounded to nearest, and they are done in this order,
which is nctab's, so that the result is the same bit for bit:

1. `su, sv, eu, ev, r`: the nearest `f64` to the start, end and `|R|`.
2. `mu = (su + eu) / 2`, `mv = (sv + ev) / 2`; `du = eu − su`, `dv = ev − sv`.
3. `c² = du·du + dv·dv`. If it is 0, there is no centre (*centre*).
4. `h² = r·r − c²/4`. If it is below `−10⁻⁹`, there is no centre (*centre*),
   unless the dialect's arc tolerance `t` for the line's units (M-1.5) is
   above 0 and the chord is
   at most `2(|R| + t)`, compared exactly from the decimals of the start, end,
   `R` and `t`; then the arc is a half circle. `h = √max(h², 0)`, `c = √c²`.
5. `nu = −dv / c`, `nv = du / c` (the unit normal to the chord, to the left of
   the direction of travel).
6. The sign `s` is −1 for a clockwise arc and +1 for a counter-clockwise one,
   negated when `R` is negative (the arc longer than 180°).
7. `cu = mu + s·h·nu`, `cv = mv + s·h·nv`.

Each of `cu`, `cv` is then rounded to 4 decimals, ties away from zero, from its
shortest decimal form (the fewest digits that read back as the same `f64`). A
value that does not fit a decimal (M-5.1) makes the line not measurable
(*range*). An `R` word with an expression is ignored, as if absent; an `R` word
whose number is out of range (L-5.2) makes the line not measurable (*range*).

**M-4.6 Centre from `I J K`.** Otherwise the centre comes from the plane's
centre words (the first word of each address). If both are missing, or either
has an expression, there is no centre (*centre*); a missing one is 0; one whose
number is out of range makes the line not measurable (*range*). The words are
offsets added exactly to the start point (M-1.3), or the centre itself when the
dialect says centres are absolute. A sum that does not fit is *range*.

**M-4.7 Arc length.** With the centre `(cu, cv)`:

1. The radius is `√((su − cu)² + (sv − cv)²)`, computed exactly; it enters the
   next steps as the `f64` nearest to its first 28 or more significant digits
   (nctab rounds it to 28).
2. `a₀ = atan2(sv − cv, su − cu)` and `a₁ = atan2(ev − cv, eu − cu)`, where the
   differences are exact and enter as the nearest `f64`, and `atan2` is that of
   the `libm` crate.
3. The sweep is `a₀ − a₁` for a clockwise arc and `a₁ − a₀` otherwise, reduced
   modulo 2π into `[0, 2π)` (the remainder of the division, plus 2π when it is
   negative). A sweep below `10⁻¹²` is a full circle, 2π.
4. The planar length is `radius × sweep`, rounded to `d` decimals from its
   shortest decimal form, ties away from zero.
5. When the delta of the normal axis (M-4.2) is not 0, the arc is helical and its
   length is `√(planar² + Δnormal²)`, computed exactly from the rounded planar
   length and rounded again.

2π is the `f64` nearest to it.

**M-4.8 Reasons.** A motion line that is not measured has one reason: *cycle*
(M-4.2), *axis* (M-4.2), *position* (M-4.2, M-4.4), *centre* (M-4.5, M-4.6) or *range*: a
value, a length, or the running total of M-4.9 does not fit a decimal of 18
digits.

**M-4.9 Path lengths.** The path of a program is the sum of the lengths of its
measured lines, kept separately for rapid, linear and arc lines, with the number
of measured lines and the number of lines not measured. A length that would make
the total of the three sums exceed 18 digits is not added; the line counts as
not measured (*range*). The cutting length is linear plus arc; the total is all
three.

**M-4.10 Determinism.** Every `f64` operation above is a basic IEEE 754
operation, except `atan2`, which comes from `libm` (pure Rust, the same code on
every platform). The results are therefore the same on every platform and
compiler. See [geometry libraries](../research/geometry-libraries.md) for the
choice.

## 5. Differences from nctab

**M-5.1 Range.** nctab's decimals are unbounded; nclex's hold 18 digits (G3). A
word whose number has more digits is out of range (L-5.2): as a G or M code it
has no effect, as a tool, offset, feed, speed or axis value it makes that
value unknown, and as an `R`, `I`, `J` or `K` word of an arc it makes the line
not measurable (M-4.5, M-4.6). A position whose incremental sum does not fit becomes unknown.

**M-5.2 Planes.** nctab accepts any two-letter plane in a profile; nclex accepts
`XY`, `ZX` and `YZ`, the only planes whose arc centre words are defined, and
refuses other values when loading a dialect.

**M-5.3 Geometry.** nctab takes square roots with `Decimal.sqrt` (28
significant digits, ties to even) and then rounds; nclex takes them exactly. The
results differ only when an exact length lies within 28 significant digits of a
rounding boundary without reaching it. nctab's `atan2` is the C library's, so it
can differ from `libm`'s in the last bit; this shows only when the product of
M-4.7 is within an ulp of a rounding boundary. Every other step of an arc is
nctab's, operation for operation. Any case found by the differential test is
listed here.

**M-5.4 Block numbers.** nctab leaves out words with the address `N`; nclex
leaves out words with the dialect's block-number address, which is `N` in every
built-in dialect.

**M-5.5 Arc tolerance.** nctab has no arc tolerance: an `R` arc whose chord
exceeds `2|R|` by more than float noise is not measured. nclex accepts an excess
of the half chord up to the dialect's arc tolerance for the line's units
(M-1.5), 0.002 mm or 0.0002 in in the built-in dialects, and measures such an
arc as a half circle. With a tolerance of 0 nclex measures what nctab
measures; the differential test uses 0 in both units.

**M-5.6 Initial units.** nctab's state has no units until a code sets them;
nclex's has the dialect's default units from the first line (M-2.2). Under the
adapter they are the profile's `units` (D-6.2), which nctab reads and does not
use. Where nctab's units are unknown, nclex's are the dialect's default
units.

**M-5.7 Feeds and speeds with an expression.** In nctab a feed or speed word
with an expression leaves the feed or the speed as it was, as nclex did before
0.7.3: after `F100` and `F#1` nctab's feed is 100. In nclex it is unknown
(M-2.5), as a tool or an offset is in both.
