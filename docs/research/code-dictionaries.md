# Code dictionaries of the built-in dialects

Research for milestone M4 ([roadmap](../roadmap.md)), started 2026-12-07.
Status: **in progress** (`generic-iso` sourced in its revision 5, 2026-12-11;
the `M` codes of `haas-mill` in its revision 5, 2026-12-15). It
answers one question per built-in dialect: which G and M
codes the control knows and what each does, with a document behind every
answer ([dialect specification](../spec/dialect.md), D-5.2).

## Why not nctab's profiles

nctab's profiles are where the built-in data starts (revision 1, with no
source; revisions 2 and 3 only give the codes they know the effects of the
tool change, the program end and length compensation, and each dialect its
default units and plane), not where it ends. They were written by hand without
sources, they are short (33 codes in `generic-iso`, 73 in `fanuc-mill`) and
they disagree with nctab's own state walk: the codes that change the state are
not always in the dictionary (`G91` in `fanuc-turn`, `G20`/`G21` and the
drilling cycles in `siemens-iso`). A missing code makes `unknown-code` warn on
correct programs.

## Sources

| Identifier | Document | Use | Access |
|---|---|---|---|
| `nist-rs274ngc-v3` | T. R. Kramer, F. M. Proctor, E. Messina, The NIST RS274NGC Interpreter, Version 3, NISTIR 6556, 17 August 2000, [doi:10.6028/NIST.IR.6556](https://doi.org/10.6028/NIST.IR.6556) | the primary source of `generic-iso` (revision 5): codes and their effects, modal groups | public; a work of the US government |
| `gost-20999-83` | GOST 20999-83, numerical control devices for metal-working equipment: coding of control program information; decree of Gosstandart of 28 March 1983, no. 1434; in force from 1 July 1984, replacing GOST 20999-78; identical to ST SEV 3585-82 | the second source of `generic-iso`: confirms NIST's codes and adds codes NIST lacks | public text (Russian); listed as in force (catalogue of 2023) |
| — | ISO 6983-1:1982, first edition (withdrawn), the free preview of 9 of its 14 pages in the iTeh standards store | read for comparison; no code rests on it, as the preview is partial and the edition withdrawn | preview public |
| — | ISO 6983-1:2009, second edition (confirmed 2025); its normative Annex E gives the G and M codes | not used | paid; its free previews hold only the front matter |
| `haas-mill-ngc` | Haas Automation, Mill Operator's Manual for the Next Generation Control, chapter 18 (M-codes), and the page of each code in Haas's G-code, M-code and setting reference; online edition, read 2026-12-15 | the `M` codes of `haas-mill` (revision 5), its `M` codes per block, and its `G4`, `G10`, `G52`, `G65`, `G92` | public, [haascnc.com](https://www.haascnc.com/service/online-operator-s-manuals/mill-operator-s-manual/mill---m-codes.html) |
| `haas-mill-ngc-manual` | Haas Automation, Mill Operator's Manual, Next Generation Control, document 96-8210, revision V, December 2025, chapter 7 (G-codes) | the `G` codes of `haas-mill` that revision 6 changes, adds or confirms | from Haas's operator's manuals, haascnc.com |
| `fanuc-0i-f-handbook` | FANUC Series 0i-MODEL F, Operation and Maintenance Handbook, B-64607EN/01: chapter 3 (G code lists, table 3.1 for machining centres, table 3.2 for lathes) and chapter 4 (program formats) | `G4`, `G10`, `G52`, `G65`, `G96`, `G97` of `fanuc-mill` (revision 5) and its `G66` (revision 6), and the G codes of `fanuc-turn` (revision 5) | not public; FANUC supplies it with the control |
| `fanuc-0i-f-descriptions` | FANUC Series 0i-MODEL F, Descriptions, B-64602EN/01: chapter 4 (feed functions), chapter 5 (program input), chapter 7 (spindle speed functions, section 7.13), chapter 8 (tool functions) | `G92` of `fanuc-mill` (revision 5) and its `G51`, `G54.1`, `G68` (revision 6), and the G code system A of `fanuc-turn` (revision 5) | not public; FANUC supplies it with the control |
| manufacturers' manuals | Siemens SINUMERIK ISO dialects programming manual; Fanuc operator's manuals for milling and turning | the vendor dialects, each named down to the control and edition | Siemens public; Fanuc not public |

Rules for using them:

- Facts only: which code exists and what it does. Descriptions are nclex's own
  words; no text or table of a source is copied, and no paid document is kept
  in the repository.
- Each fact is read in the document itself, at the table or clause given here,
  not in a summary of it.
- A code that two sources describe differently is recorded here with both, and
  the dialect follows the one for its control.
- LinuxCNC's documentation may confirm a behaviour; LinuxCNC is GPL-2.0 and
  nclex takes no code from it.

## Known questions

- **Fanuc lathes.** Revision 5 of `fanuc-turn` follows the G code system A
  (section `fanuc-turn` below). Open: a diameter `X` is read as written, as
  the documents read give no rule for `I`, `K` and `R` on a diameter axis;
  FANUC's operator's manual for the Series 0i-F may give it.
- **Haas lathes.** On 2026-12-12 neither the lathe operator's manual nor the
  code reference on haascnc.com could be read: automated reading was refused
  (HTTP 403) and the pages showed no content in a browser. No Haas lathe fact
  is recorded here; `haas-turn` waits for a copy of the manual.
- **Codes with several effects.** `M30` stops the spindle and, on many
  controls, the coolant; revision 1 keeps 0.3's single effect, which
  `generic-iso` and `haas-mill` leave in their revisions 5.
- **Siemens in ISO mode.** Which ISO codes the ISO dialect mode accepts, and
  how its own cycles appear in it.

## Results

### `generic-iso`

Read on 2026-12-11, each in its own text:

- NISTIR 6556: Table 4 (modal groups, p. 20), Table 5 (G codes, p. 22),
  Table 7 (M codes, p. 38), sections 3.6.1 to 3.6.3 (program stop and end,
  spindle, tool change; pp. 38–39).
- GOST 20999-83: Table 4 (preparatory functions, with its notes 1 to 6),
  Table 5 (what they do), Table 7 (miscellaneous functions: before or after
  the block's motion, until cancelled or in the block only), Table 8 (what
  they do), section 8 (the recommended initial state).
- ISO 6983-1:1982, the free preview: clauses 3.11 (units), 8.3 (tool offset),
  11 (constant surface speed), 12 (dwell), 13 (states at power-on and after
  `M02`/`M30`).

**How revision 5 is made.** NIST RS274NGC v3 is the primary source: of the
open documents it is the only one that gives each code it lists one meaning.
GOST 20999-83 is a coding standard that leaves much to the maker of a control
(its notes 1 to 4 to Table 4); it confirms NIST's codes and adds codes NIST
does not have. A code is in the tables when a source defines it and either
nclex can express what it does to the state (M-1.1), or it changes nothing the
state holds. A code that would leave a part of the state wrong (the motion
mode, the feed mode, a position) is left out, so that `unknown-code` says that
nclex does not follow it rather than nclex following it wrongly. Each code
names one source: NIST where NIST defines it, GOST otherwise.

**The codes of revision 5.**

| Code | Effects | Source | GOST 20999-83 | NIST RS274NGC v3 |
|---|---|---|---|---|
| G0 | rapid | `nist-rs274ngc-v3` | rapid positioning | rapid positioning |
| G1 | linear | `nist-rs274ngc-v3` | linear interpolation | linear interpolation |
| G2, G3 | arc-cw, arc-ccw | `nist-rs274ngc-v3` | circular interpolation | circular or helical interpolation |
| G4 | none | `nist-rs274ngc-v3` | dwell; its group is left to the control (note 2) | dwell, not modal |
| G8, G9 | none | `gost-20999-83` | acceleration, deceleration, in the block only | not known |
| G17, G18, G19 | planes | `nist-rs274ngc-v3` | planes | planes |
| G20, G21 | inch, mm | `nist-rs274ngc-v3` | not defined (the standard asks for a units code without numbering it) | inch, millimetre |
| G28, G30 | reference-return | `nist-rs274ngc-v3` | not defined (G28 permanently) | return to home, to the secondary home |
| G40, G41, G42 | comp-off, comp-left, comp-right | `nist-rs274ngc-v3` | cancel tool compensation; cutter compensation left, right | cancel; cutter radius compensation left, right |
| G43 | length-comp-positive | `nist-rs274ngc-v3` | tool position offset, positive | tool length offset, plus |
| G49 | length-comp-off | `nist-rs274ngc-v3` | not defined | cancel tool length offset |
| G53 | reference-return | `nist-rs274ngc-v3` | cancels the work offset, in the block only | a move in machine coordinates, in the block only |
| G54 to G59 | none | `nist-rs274ngc-v3` | work offsets 1 to 6 | work coordinate systems 1 to 6 |
| G59.1, G59.2, G59.3 | none | `nist-rs274ngc-v3` | not known | work coordinate systems 7 to 9 |
| G61, G61.1, G64 | none | `nist-rs274ngc-v3` | not defined | path control: exact path, exact stop, continuous |
| G80 | cancel-cycle | `nist-rs274ngc-v3` | cancel canned cycle | cancel motion mode |
| G81 to G89 | cycle | `nist-rs274ngc-v3` | canned cycles 1 to 9 | the nine canned cycles |
| G90, G91 | absolute, incremental | `nist-rs274ngc-v3` | absolute, incremental | absolute, incremental |
| G94 | feed-per-minute | `nist-rs274ngc-v3` | feed per minute | units per minute |
| G95 | feed-per-revolution | `gost-20999-83` | feed per revolution | not known |
| G96, G97 | speed-surface, speed-rpm | `gost-20999-83` | constant cutting speed, revolutions per minute (the `S` word's meaning); a lathe starts in `G97` | not known |
| G98, G99 | none | `nist-rs274ngc-v3` | not defined | return level of canned cycles |
| M0, M1 | none | `nist-rs274ngc-v3` | program stop, stop with confirmation: spindle, coolant and feed stop until restarted | program stop, optional stop: the program pauses |
| M2, M30 | spindle-stop, coolant-off, program-end | `nist-rs274ngc-v3` | end of program, end of data: spindle, feed and coolant stop | end of program: spindle and coolant stop, and modes are reset |
| M3, M4 | spindle-cw, spindle-ccw | `nist-rs274ngc-v3` | spindle clockwise, counter-clockwise | spindle clockwise, counter-clockwise |
| M5 | spindle-stop | `nist-rs274ngc-v3` | spindle stop, and coolant off | spindle stop |
| M6 | spindle-stop, tool-change | `nist-rs274ngc-v3` | tool change, which may stop the spindle and the coolant | tool change; the spindle is stopped after it, the coolant is not |
| M7, M8 | coolant-on | `nist-rs274ngc-v3` | coolant 2 and 1 on | mist and flood on |
| M9 | coolant-off | `nist-rs274ngc-v3` | coolant off | mist and flood off |
| M10, M11 | none | `gost-20999-83` | clamp, unclamp | not known |
| M19 | spindle-stop | `gost-20999-83` | spindle stop at a set angle | not known |
| M48, M49 | none | `nist-rs274ngc-v3` | cancel M49; cancel manual overrides | overrides enabled, disabled |
| M58, M59 | none | `gost-20999-83` | cancel M59; constant spindle speed | not known |
| M60 | none | `nist-rs274ngc-v3` | not defined | pallet change and program stop |

That is 50 G codes and 19 M codes, each with a source.

**M codes per block** (D-1.5): NIST RS274NGC v3 allows a line zero to four
`M` words, and no two of one modal group (section 3.3.5). GOST 20999-83 gives
no limit: its sections 2.4 and 2.5 limit only repeated dimension words and
interpolation parameters, and `G` words of one group. `generic-iso` allows four, from NIST. The rule on two `M` words of
one modal group is not taken: nclex's modal groups (D-1.4) hold the effects
of the state, not NIST's groups of `M` codes, which also hold codes without
effect (`M0`, `M1`, `M60` with `M2` and `M30`).

**Implied point** (D-1.6): GOST 20999-83 allows a number with an implied
decimal point or with an explicit one (section 3.1.2), leaves the place of an
implied point to the format of each control (3.1.3), and reads a number
without a point as an integer in a program written with points (3.1.4). NIST
RS274NGC v3 reads a number without a point as written (3.3.2.1). Neither gives
a control's addresses for an implied point, so `generic-iso` names none.

**Where the sources differ.** Revision 5 follows NIST:

- `M5`: GOST 20999-83 also switches the coolant off; NIST stops only the
  spindle.
- `M0`, `M1`: GOST 20999-83 stops the spindle, the coolant and the feed until
  the program is restarted; NIST only pauses the program. They get no effect.
- `M6`: NIST stops the spindle after the tool change; GOST 20999-83 says the
  tool change may stop it. Revision 5 gives `M6` `spindle-stop`, so that a cut
  after a tool change needs the spindle started again.
- `G43`, `G40`: in GOST 20999-83 and in ISO 6983-1:1982 (clause 8.3), `G43`
  and `G44` are a tool position offset added to or subtracted from the axis
  values of the block, whether for one block or several is left to the control
  (note 4), and `G40` may cancel them (note 3). In NIST `G43` is a tool length
  offset, modal, cancelled by `G49`, and `G40` cancels the cutter compensation
  only.
- Units: ISO 6983-1:1982 (clause 3.11.2) names `G70` and `G71` for inch and
  metric input, GOST 20999-83 names no code, NIST names `G20` and `G21`.
- `M2`, `M30`: both stop the spindle and the coolant; NIST also resets the
  plane, distance mode, feed mode, compensation and motion mode, GOST 20999-83
  and ISO 6983-1:1982 recommend a reset. nclex gives them no reset: it would
  matter only after the end of the program, which lint reports already.

**Left out of revision 5,** so that `unknown-code` reports them:

- `G73`, `G74`, `G76`: no source knows them (GOST 20999-83 leaves `G64` to
  `G79` undefined; NIST does not have them). They were in revisions 1 to 4 from
  nctab's profile, as Fanuc's peck drilling, reverse tapping and fine boring
  cycles.
- `G6` (parabolic interpolation), `G33` to `G35` (thread cutting), `G63`
  (tapping), `G38.2` (probing): motions nclex does not model; known, they would
  leave the previous motion mode in the state.
- `G93` (inverse time feed): in both sources, but a feed mode nclex does not
  model; known, it would leave feed per minute in the state.
- `G10`, `G92`, `G92.1` to `G92.3`: they set coordinates or offsets. Known,
  `G10`'s axis words would be read as a move, and so would `G92`'s in
  incremental mode.
- `G44`: NIST does not have it, and GOST 20999-83 leaves whether it holds for
  one block or several to the control.
- `G70`, `G71`: only the withdrawn edition of ISO 6983 names them, and on Fanuc
  lathes the same numbers are cycles.

### `fanuc-mill`

Read on 2026-12-15 in FANUC's operation and maintenance handbook for the
Series 0i-F (B-64607EN/01) and FANUC's descriptions of the Series 0i-F
(B-64602EN/01). Only seven codes take their data from them in revision 5,
those whose axis words are not a move and those of the speed group; the
rest of the table stays nctab's, without a source, until the table is read
whole.

| Code | Effect | What the handbook says |
|---|---|---|
| G4 | no-move | dwell, group 00 (table 3.1); `G04 X_` or `G04 P_` (chapter 4) |
| G10 | no-move | programmable data input, group 00 (table 3.1); `G10 L2 Pp IP_` sets a workpiece origin offset, the axis words its value (chapter 4) |
| G52 | no-move | local coordinate system setting, group 00 (table 3.1); `G52 IP_` (chapter 4) |
| G65 | call | macro call, group 00 (table 3.1); `G65 P_ L_` with arguments: `P` the program, `L` the repetitions (chapter 4, section 5.6.1) |
| G92 | speed-limit, set-position | `G92 IP_` sets the workpiece coordinate system so that the current tool position is at the position given (descriptions, section 5.18.2.1); `G92 S_` sets the maximum spindle speed (table 3.1, chapter 4; descriptions, section 7.13) |
| G96, G97 | speed-surface, speed-rpm | constant surface speed control and its cancel, group 13, `G97` at power-on (table 3.1); with `G96` the `S` word is the surface speed in m/min or feet/min, with `G97` the spindle speed in min⁻¹, and `G96` is modal (descriptions, section 7.13) |

`G52` and `G10` change offsets, which nclex does not apply, as for `G54` to
`G59`: the positions keep their values. The descriptions say that `G52`
makes the commanded position the zero point of a local coordinate system
(section 5.18.3); nclex keeps the positions in the coordinates the program
had, as for `G54` to `G59`.

**Revision 6.** Read on 2026-12-31 in the same two documents, for issue
[#92](https://github.com/0ndrec/nclex/issues/92):

| Code | Effect | What the documents say |
|---|---|---|
| G51 | no-move | scaling, group 11 (handbook, table 3.1); `G51 IP_ P_` or `G51 IP_ I_ J_ K_`, `IP_` being the centre in absolute programming, in `G91` too; without it the centre is the position where `G51` is given (descriptions, section 5.43) |
| G54.1 | none | additional workpiece coordinate systems, 48 or 300, listed beside `G54` in group 14 (table 3.1); `G54.1 Pn` (descriptions, section 5.21) |
| G66 | call | modal macro call, group 12 (table 3.1); `G66 P_ L_` with arguments, as `G65`; the macro is called after each later block that moves an axis, until `G67` (handbook, section 5.6.2) |
| G68 | no-move | coordinate system rotation or 3-dimensional coordinate conversion, group 16 (table 3.1); the axis words are the centre, always absolute, and without them it is the position where `G68` is given (descriptions, sections 5.44 and 5.45) |

Read there too and left out of the dialect, so that the axes beside them are
unknown (M-2.6): `G50.1` and `G51.1`, whose axis words name mirrored axes and
their axis of symmetry (section 5.47), `G68.2` and `G68.3`, whose axis words
are the origin of a new coordinate system (section 5.46), and `G92.1`, whose
axis words only name axes (section 5.19). Each changes the coordinates the
program is written in, and `unknown-code` says that nclex does not follow it.

### `fanuc-turn`

Read on 2026-12-15 in FANUC's handbook (B-64607EN/01, table 3.2, the G code
list of the lathe system, which gives systems A, B and C side by side) and
descriptions (B-64602EN/01) for the Series 0i-F. FANUC's documents describe
system A for lathes; revision 5 follows it. Every `G` code of revision 4
that system A has takes its source from table 3.2, with the effect below;
the codes of the table that revision 4 does not list are not added yet, so
`unknown-code` still warns on them. The `M` codes stay nctab's.

| Code | Effect | What the sources say |
|---|---|---|
| G0 to G3 | rapid, linear, arc-cw, arc-ccw | group 01 (table 3.2) |
| G4 | no-move | dwell, `G04 X(U,P)_`, the axis word being the time (descriptions, section 3.11) |
| G10 | no-move | programmable data input (table 3.2; handbook, chapter 4) |
| G17, G18, G19 | plane-xy, plane-zx, plane-yz | group 16, `G18` at power-on (table 3.2) |
| G20, G21 | inch, mm | group 06 (table 3.2) |
| G28, G30 | reference-return | return to the reference position, and to the 2nd to 4th (table 3.2) |
| G32 | none | thread cutting, group 01 (table 3.2); left without effect, as in revision 4 |
| G40, G41, G42 | comp-off, comp-left, comp-right | tool nose radius compensation, group 07 (table 3.2) |
| G50 | speed-limit, set-position | coordinate system setting or maximum spindle speed clamp (table 3.2); `G50 IP_` sets the coordinate system so that the current tool position has the coordinates given (descriptions, section 5.18.2.1), and `G50 S_` clamps the spindle speed (chapter 4) |
| G52 | no-move | local coordinate system setting (table 3.2; descriptions, section 5.18.3) |
| G53 | reference-return | machine coordinate system setting: a move in machine coordinates (descriptions, section 5.18.1) |
| G54 to G59 | none | workpiece coordinate systems 1 to 6, group 14 (table 3.2) |
| G65 | call | macro call, group 00 (table 3.2) |
| G70 | no-move | finishing cycle; at its end the tool goes back to the start point in rapid traverse (descriptions, section 5.36.4) |
| G71, G72, G73 | call | stock removal in turning and in facing, pattern repeating; `U`, `W`, `R` are a depth of cut, finishing allowances and escapes (descriptions, sections 5.36.1 to 5.36.3); the text does not say where the tool stops |
| G74, G75, G76 | call | end face peck drilling, outer and internal diameter drilling, multiple threading; `X(U)` and `Z(W)` are points of the cycle (descriptions, sections 5.36.5 to 5.36.7); the text does not say where the tool stops |
| G80 | cancel-cycle | canned cycle for drilling cancel, group 10 (table 3.2) |
| G81 to G85, G87 to G89 | cycle | drilling cycles, group 10 (table 3.2); there is no `G86` |
| G90, G92, G94 | cycle, no-move | outer and internal diameter cutting, threading and end face turning cycles, group 01 (table 3.2; descriptions, section 5.35, where system B calls them `G77` to `G79`); `X(U)` and `Z(W)` give the cutting end point A', and the figures show four moves from the start point A back to A |
| G96, G97 | speed-surface, speed-rpm | constant surface speed control on and off, group 02, `G97` at power-on (table 3.2); what the `S` word is in each (descriptions, section 7.13) |
| G98, G99 | feed-per-minute, feed-per-revolution | group 05; feed per revolution at power-on in the lathe system (table 3.2; descriptions, sections 4.3 and 4.4) |

`G91` and `G95` are gone: in system A, absolute and incremental programming
are told by the address (descriptions, section 5.10 and table 5.10 (a)), and
`G94` and `G95` are the system B and C codes of the feed modes.

**Addresses.** `U`, `W`, `V` and `H` are the incremental addresses of `X`,
`Z`, `Y` and `C`, and `A` and `B` have none (table 5.10 (a)); in system A
`U`, `V` and `W` cannot be axis names (descriptions, section 1.7.1).
Revision 5 gives `U`, `W`, `V` and `H` to `X`, `Z`, `Y` and `C`, and takes
`U` and `W` out of the axes. On a lathe the lowest one to three digits of the
`T` word are the offset number (descriptions, section 8.1), and the table of
addresses gives the offset numbers `D` and `H` to the machining centre only
(table 5.7 (a)): revision 5 has no radius-offset and no length-offset word,
where revision 4 had nctab's `D` and `H`.

**Cycles and positions.** Each line of a `G90`, `G92` or `G94` cycle,
including the lines that only give a new end point, leaves the positions
where they were, as the tool ends each pass at the start point (M-2.5,
M-2.6); the lines are not measured. After `G71` to `G76` every position is
unknown until the program gives it again. The finishing shape of `G70` to
`G73` is in blocks of the program that nclex reads as moves in their order:
their lengths count in the path, though the control runs them only inside
the cycles.

### `haas-mill`

Read on 2026-12-15 on haascnc.com, in a browser: chapter 18 (M-codes) of the
Mill Operator's Manual for the Next Generation Control, whose section 18.1
lists the `M` codes and says that a block has one `M` code at most, and the
page of each code in Haas's G-code, M-code and setting reference, for what
the codes do to the spindle and the coolant (`M2`, `M6`, `M8`/`M9`, `M16`,
`M19`, `M30`, `M88`/`M89`, `M199`). The `G` codes were not read again: they
stay those of revision 4, from nctab's profile, without a source.

**Revision 6** takes these `G` codes from Haas's operator's manual of December
2025 (96-8210, revision V), read on 2026-12-31 for issue
[#92](https://github.com/0ndrec/nclex/issues/92):

| Code | Effect | What the manual says |
|---|---|---|
| G12, G13 | none | circular pocket milling, group 00; `Z` is the depth of cut, or the increment with `G91` and a count `L`; no `X`, `Y`; the examples retract from the depth on the next line (section 7.1.7) |
| G31 | reference-return | feed until skip, group 00; the axes move to the point given or until the probe signals, where they stop, and the program goes on (section 7.1.12) |
| G47 | call | text engraving, group 00; `X`, `Y` are the start of the text, `Z` the depth and `R` the return plane (section 7.1.19); where the tool ends along the text is not said |
| G51 | no-move | scaling, group 11; `X`, `Y`, `Z` are the centre, and without them the last commanded position (section 7.1.22) |
| G68 | no-move | rotation, group 16; the axis words are the centre in the plane, and without them it is the current location (section 7.1.31) |
| G110 to G129 | none | additional coordinate systems, group 12, which work as `G54` to `G59` (section 7.1.58) |
| G154 | none | one of 99 additional work offsets by `P1` to `P99`, group 12; `P1` to `P20` are `G110` to `G129` (section 7.1.63) |

Open:

- `G107`, cylindrical mapping, which the dialect knows without effect: the
  manual lists axis words for it (section 7.1.57) and does not say whether they
  move the axes.
- `G77`, back boring, which the dialect knows without effect: it is a canned
  cycle of group 09 in the manual.
- The codes of the manual's list (section 7.1) that the dialect does not know,
  such as `G35` to `G37`, `G66`, `G70` to `G72` and `G150`. They give
  `unknown-code`, and the axes beside them are unknown.

**How revision 5 is made.** As for `generic-iso`: a code is in the table when
the manual defines it and either nclex can express what it does to the state,
or it changes nothing the state holds. Every `M` code of the manual is in;
none was left out. Through-spindle coolant (TSC) is a coolant of its own,
which the state does not hold: its coolant is the one `M7`, `M8` and `M9`
switch. So `M88` changes no state (the control stops the spindle and starts
it again), while `M89` stops the spindle, which the control does not start
again; `M6`, `M16` and `M30` stop all coolant, TSC included, and get
`coolant-off`.

**The `M` codes of revision 5,** each with the source `haas-mill-ngc`:

| Code | Effects | What the manual says it does |
|---|---|---|
| M0, M1 | none | program stop, optional stop |
| M2 | program-end | ends the program; nothing is said of the spindle |
| M3, M4, M5 | spindle-cw, spindle-ccw, spindle-stop | spindle forward, reverse, stop |
| M6 | tool-change, spindle-stop, coolant-off | tool change; stops the spindle and all coolant |
| M7, M8 | coolant-on | shower coolant, coolant on |
| M9 | coolant-off | coolant off |
| M10, M11 | none | engage, release the fourth axis brake |
| M12, M13 | none | engage, release the fifth axis brake |
| M16 | tool-change, spindle-stop, coolant-off | the same as `M6` |
| M19 | spindle-stop | orients the spindle to an angle |
| M21 to M25 | none | optional user functions, waiting for M-fin |
| M29, M59, M69 | none | set an output relay (with M-fin), set, clear one |
| M30 | spindle-stop, coolant-off, program-end | end and reset: spindle and all coolant stop |
| M31, M33 | none | chip conveyor forward, stop |
| M34, M35 | none | coolant spigot one step on, back |
| M36, M48, M50 | none | pallet part ready, pallet check, pallet change |
| M39 | none | rotate the tool turret |
| M41, M42 | none | low, high gear override |
| M46, M96 | none | jump to a line, on a condition, as the calls below |
| M51 to M55, M61 to M65 | none | set, clear optional user `M` codes |
| M70, M71 | none | workholding clamp, unclamp |
| M73, M74 | none | tool air blast on, off |
| M75 | none | sets the reference point of `G35` or `G136` |
| M78, M79 | none | alarm if the skip signal is, is not found |
| M80, M81 | none | automatic door open, close |
| M82, M86 | none | tool unclamp, clamp |
| M83, M84 | none | automatic air gun on, off |
| M88 | none | through-spindle coolant on |
| M89 | spindle-stop | through-spindle coolant off; the spindle stays stopped |
| M90, M91 | none | fixture clamp input on, off |
| M95 | none | sleep mode |
| M97, M98, M99 | none | local subprogram call, subprogram call, return or loop |
| M104, M105 | none | probe arm extend, retract |
| M109 | none | interactive user input |
| M116, M117 | none | vise air chip blast on, off |
| M130, M131 | none | display media, cancel it |
| M138, M139 | none | spindle speed variation on, off |
| M158, M159 | none | mist condenser on, off |
| M160 to M163 | none | PulseJet: cancel, continuous, single, modal |
| M180, M181 | none | automatic window open, close |
| M199 | program-end | pallet or part load, or the end of the program |
| M300 | none | a custom sequence for an automatic loader or robot |

That is 87 `M` codes, each with a source. The jumps, calls and returns are
known without effect, as in revision 4: the walk follows the lines in their
order (M-3.1) and leaves control flow to the caller.

**M codes per block** (D-1.5): one, from section 18.1 of the manual.

**What nctab's profile had wrong.** It named `M11` the tool unclamp and `M12`
the tool clamp, did not know `M10` and `M13`, and gave `M30` only its
spindle stop and `M6` only its tool change.

**Five `G` codes** take their data from Haas's code pages in revision 5,
those whose axis words are not a move; the other `G` codes stay nctab's.

| Code | Effect | What Haas's page says |
|---|---|---|
| G4 | no-move | dwell for the time in `P` |
| G10 | no-move | sets offsets: `L` the kind, `P` which, the axis words their values |
| G52 | no-move | a shift of all work coordinate systems |
| G65 | call | calls a subprogram as a macro, the other words its arguments; the macro may move the tool |
| G92 | set-position | moves no axis; shifts the work coordinate systems so that the axis words become the current position |
