# Modal state specification

Status: sections 1–2 and 3.1, 3.4 are **normative** (feature `sim` for 2–3);
the index (M-3.2, M-3.3) and geometry (section 4) are a **draft for M3**. The
reference is nctab 0.2.1 (`core/state.py`, `geom/arc.py`, `ops/path.py`); every
difference from it is listed in section 5 and in
[compatibility with nctab](../compatibility.md).

The modal state answers, for any line of a program, "what is the control doing
here": which motion mode is active, in which plane, absolute or incremental,
with which tool, feed and spindle, and where the axes are. It is analysis only:
nothing here executes macros (see the non-goals in [goals](../goals.md)) or
models machine kinematics.

## 1. Dialect data

**M-1.1 Code effects.** A dialect maps G and M codes to effects. A code is an
integer; `G54.1` and other codes with a fraction have no effect. The effects are:

| Effect | Built-in G codes | Built-in M codes |
|---|---|---|
| Motion: rapid, linear, arc clockwise, arc counter-clockwise | 0, 1, 2, 3 | |
| Motion: canned cycle (the code is kept) | 73, 74, 76, 81–89 | |
| Cancel canned cycle (no motion mode) | 80 | |
| Plane XY, ZX, YZ | 17, 18, 19 | |
| Distance mode absolute, incremental | 90, 91 | |
| Cutter compensation off, left, right | 40, 41, 42 | |
| Units inch, millimetre | 20, 21 | |
| Feed per minute, per revolution | 94, 95 | |
| Reference return (destination unknown) | 28, 30, 53 | |
| Spindle clockwise, counter-clockwise | | 3, 4 |
| Spindle stop | | 2, 5, 19, 30 |
| Coolant on, off | | 7, 8 on; 9 off |

The five built-in dialects share this table. A dialect can map or unmap any code.

**M-1.2 Word addresses.** A dialect names the address of the tool number (`T`),
radius offset (`D`), length offset (`H`), feed (`F`) and spindle speed (`S`).
Each is an ASCII letter stored in upper case.

**M-1.3 Arc centres.** A dialect says whether `I J K` are offsets from the arc's
start point (the built-in default, Fanuc) or absolute coordinates.

**M-1.4 File form.** With the `serde` feature the file keys are nctab's:
`planes` (for example `{ G17 = "XY", G18 = "ZX", G19 = "YZ" }`), `absolute` and
`incremental` (`"G90"`, `"G91"`), `tool_word`, `radius_comp`, `length_comp`,
`feed`, `spindle` and `arc_center_absolute`. A plane is one of `XY`, `ZX`, `YZ`.
Codes the file does not mention keep the built-in effects of M-1.1. The other
effects of M-1.1 have no file key yet.

## 2. State of a line

**M-2.1 Contents.** A state holds: the motion mode (none, one of the four
motions, or a canned cycle with its code); the plane; the distance mode; cutter
compensation; units (unknown until `G20` or `G21`); feed mode; tool, radius
offset and length offset (integers, each unknown until set); feed and spindle
speed (decimals, unknown until set); the spindle (clockwise, counter-clockwise,
stopped); coolant (on or off); and, for each axis of the dialect, the position at
the start and at the end of the line (a decimal, or unknown).

**M-2.2 Initial state.** Before the first line: no motion mode, the plane of `G17`
in the dialect (XY if `G17` is not a plane code), absolute, compensation off,
units unknown, feed per minute, tool and offsets unknown, feed and speed unknown,
spindle stopped, coolant off, every position unknown.

**M-2.3 State of a line.** The state of line `i` is the state of line `i − 1`
(the initial state for line 0) with the words of line `i` applied as follows. The
state is the one in effect *for* the line: a `G91` in a block makes that block's
own coordinates incremental (Fanuc semantics).

**M-2.4 Lines without effect.** Blank, comment and header lines (L-6), and lines
with no word other than the block number, change nothing except that the start of
every axis becomes its end.

**M-2.5 Words, in order.** The words of the line, left to right, excluding the
block number:

- a `G` or `M` word whose value is an integer applies its code's effect, if any
  (M-1.1). A later word overrides an earlier one in the same group;
- a tool, radius-offset or length-offset word sets that number if its value is an
  integer, and makes it unknown otherwise (a fraction, an expression, a number
  out of range);
- a feed or speed word with a number sets it; an expression leaves it unchanged;
- an axis word is collected for M-2.6;
- other words have no effect.

**M-2.6 Positions.** After all words are applied, every axis starts the line at
its previous end. Then, for each collected axis word in order:

- if the line has a reference-return code, the axis end becomes unknown;
- if the value is not a number, it becomes unknown;
- in absolute mode, the end is the value;
- in incremental mode, the end is the previous end plus the value, or unknown if
  the previous end is unknown.

Axes without a word keep their position.

**M-2.7 Moving line.** A line is a *motion line* if its kind is motion (L-6) and
its state has a motion mode.

**M-2.8 Exactness.** Positions, feed and speed are exact decimals (G3); the sum
in incremental mode is exact.

## 3. Walking a program

**M-3.1 Walk.** The states of a program, or of a range of its lines, are produced
in order by applying M-2.3 line by line. A walk over lines `a..b` starts from the
state of line `a − 1`, which is computed first.

**M-3.2 Index.** A state index keeps snapshots: the state before line `k ×
stride` for `k = 0, 1, …` (stride 256 unless chosen otherwise, at least 1).
Snapshots are taken lazily, as walks pass them. The state of line `i` is computed
from the nearest snapshot at or before `i` by applying at most `stride` lines;
past the last line there is no state.

**M-3.3 Edits.** The snapshot before line `s` depends only on lines `0..s`. After
an edit whose first changed line is `c`, the index forgets the snapshots with
`s > c`, and only those. A state asked for afterwards is the same as one computed
by a fresh walk (checked by a property test over random edits). The index is
used with one program; it does not see edits it is not told about.

**M-3.4 Cost.** A walk allocates nothing per line; a state is a fixed-size value.

## 4. Geometry

**M-4.1 Rounding.** Every length and every computed centre is rounded to a number
of decimals given by the caller, ties away from zero. Intermediate values are
exact unless this section says otherwise.

**M-4.2 Straight moves.** The length of a rapid or linear motion line is
`√(Δx² + Δy² + Δz²)` over the axes `X`, `Y`, `Z` that the dialect has, computed
exactly and then rounded. An axis that is unknown at both ends did not move and
contributes zero; an axis known at only one end makes the line not measurable.

**M-4.3 Arc plane.** An arc lies in the plane of its state: XY with centre words
`I J`, ZX with `K I`, YZ with `J K`. The first and second plane axes are `u` and
`v`; the third axis is the normal.

**M-4.4 Centre from `R`.** When the line has an `R` word with a number, the
centre lies on the perpendicular bisector of the chord at distance
`h = √(R² − c²/4)` from the midpoint, where `c` is the chord length. For a
clockwise arc with positive `R` the centre is to the right of the direction of
travel; a counter-clockwise arc, or a negative `R` (the arc longer than 180°),
puts it on the other side, and both together put it back. The centre is rounded
to 4 decimals. A zero-length chord, or `R² − c²/4 < −10⁻⁹`, makes the line not
measurable; a value between `−10⁻⁹` and 0 counts as 0.

**M-4.5 Centre from `I J K`.** Otherwise the centre comes from the plane's centre
words: a missing word is 0, but if both are missing, or either is not a number,
the line is not measurable. The words are offsets from the start point, or
absolute when the dialect says so (M-1.3).

**M-4.6 Arc length.** The radius is the distance from the start point to the
centre. The sweep is the angle from start to end around the centre, in the arc's
direction, in `(0, 2π]`; an end within `10⁻¹²` rad of the start is a full circle.
The planar length is radius × sweep, rounded. A helical arc (one that also moves
along the normal) has length `√(planar² + Δnormal²)`, rounded again.

**M-4.7 Path lengths.** The path of a program is the sum of the rapid, linear and
arc lengths of its motion lines, kept separately, with the count of measured
segments and of lines that were not measurable. Canned-cycle lines are counted as
not measurable.

**M-4.8 Floating point.** The sweep is computed in `f64` with the platform
independent `atan2` of the `libm` crate, so results are the same on every
platform. The radius enters the product as the `f64` nearest to its exact value.
See [geometry libraries](../research/geometry-libraries.md) for the choice.

## 5. Differences from nctab

**M-5.1 Range.** nctab's decimals are unbounded; nclex's hold 18 digits (G3). A
word whose number has more digits is out of range (L-5.2): as a G or M code it
has no effect, and as a tool, offset, feed, speed or axis value it makes that
value unknown. A position whose incremental sum does not fit becomes unknown.

**M-5.2 Planes.** nctab accepts any two-letter plane in a profile; nclex accepts
`XY`, `ZX` and `YZ`, the only planes whose arc centre words are defined, and
refuses other values when loading a dialect.

**M-5.3 Geometry rounding.** nctab computes `R` centres and sweeps from Python
floats; nclex computes everything but the sweep exactly. The results agree after
rounding except within one float ulp of a rounding boundary; any case found by the
differential test is listed here.

**M-5.4 Block numbers.** nctab leaves out words with the address `N`; nclex
leaves out words with the dialect's block-number address, which is `N` in every
built-in dialect.
