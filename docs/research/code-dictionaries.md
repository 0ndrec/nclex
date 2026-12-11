# Code dictionaries of the built-in dialects

Research for milestone M4 ([roadmap](../roadmap.md)), started 2026-12-07.
Status: **in progress** (`generic-iso` sourced, 2026-12-07). It answers one question per built-in dialect: which G and M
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
| `iso-6983-1-2009` | ISO 6983-1:2009, Annex E | the base vocabulary of `generic-iso` | paid; not yet available to the project |
| `gost-20999-83` | GOST 20999-83, numerical control devices for metal-working equipment: coding of control program information; decree of Gosstandart of 28 March 1983, no. 1434; in force from 1 July 1984, replacing GOST 20999-78; identical to ST SEV 3585-82 | `generic-iso` until ISO 6983-1 is available | public text (Russian); listed as in force (catalogue of 2023) |
| `nist-rs274ngc-v3` | T. R. Kramer, F. M. Proctor, E. Messina, The NIST RS274NGC Interpreter, Version 3, NISTIR 6556, 17 August 2000, [doi:10.6028/NIST.IR.6556](https://doi.org/10.6028/NIST.IR.6556) | codes and their effects in the RS-274 family | public; a work of the US government |
| manufacturers' manuals | Haas mill operator's manual; Siemens SINUMERIK ISO dialects programming manual; Fanuc operator's manuals for milling and turning | the vendor dialects, each named down to the control and edition | Haas and Siemens public; Fanuc not public |

Rules for using them:

- Facts only: which code exists and what it does. Descriptions are nclex's own
  words; no text or table of a source is copied, and no paid document is kept
  in the repository.
- A code that two sources describe differently is recorded here with both, and
  the dialect follows the one for its control.
- LinuxCNC's documentation may confirm a behaviour; LinuxCNC is GPL-2.0 and
  nclex takes no code from it.

## Known questions

- **Fanuc lathes.** In the G code system A, `G90` is a turning cycle and
  incremental moves use the addresses `U` and `W`, not `G91`; revision 1 of
  `fanuc-turn` gives `G90`/`G91` the distance effects of 0.3. The fix may need
  a dialect field beyond codes (distance by address).
- **Codes with several effects.** `M30` stops the spindle and, on many
  controls, the coolant; revision 1 keeps 0.3's single effect.
- **Siemens in ISO mode.** Which ISO codes the ISO dialect mode accepts, and
  how its own cycles appear in it.

## Results

### `generic-iso`

Sources read: GOST 20999-83 (tables of addresses, preparatory and
miscellaneous functions, canned cycles, and the recommended initial state) and
NISTIR 6556 (modal groups, sections 3.5 and 3.6 on G and M codes). The two
agree on the core of the language and differ at its edges: GOST 20999-83 is a
coding standard that leaves many codes to the control maker, NIST describes one
interpreter for machining centres.

**The codes of revision 1 against the sources.** Revision 1 is the M-1.1 table
of 0.3 plus nctab's profile. For the codes of M-1.1:

| Code | Effect in revision 1 | GOST 20999-83 | NIST RS274NGC v3 | Source for a sourced revision |
|---|---|---|---|---|
| G0, G1, G2, G3 | rapid, linear, arcs | same | same | both |
| G17, G18, G19 | planes | same | same | both |
| G20, G21 | inch, mm | not assigned: the standard asks for a units code without naming it | inch, mm (modal group 6) | `nist-rs274ngc-v3` |
| G28, G30 | reference return | not assigned (G28 permanently, G30 free) | return to home position 1 and 2 | `nist-rs274ngc-v3` |
| G40, G41, G42 | compensation off, left, right | same | same | both |
| G53 | reference return | cancels the work offsets, for one block | a move in machine coordinates, for one block | both: the end point is not in program coordinates |
| G73, G74, G76 | cycles | not assigned | not known | none: a debt (no source), Fanuc's peck, reverse tapping and fine boring cycles |
| G80 | cancel cycle | same | same | both |
| G81 to G89 | cycles | the nine canned cycles | the nine canned cycles, the same in each code | both |
| G90, G91 | absolute, incremental | same | same | both |
| G94 | feed per minute | same | same | both |
| G95 | feed per revolution | same | not known | `gost-20999-83` |
| M2, M30 | spindle stop | end of program: stops the spindle, the coolant and the feed, and returns the control to its initial state | end of program: stops the spindle and the coolant, and resets plane, distance, feed mode, compensation and motion mode | both, and both add `coolant-off` |
| M3, M4, M5 | spindle cw, ccw, stop | same | same | both |
| M7, M8, M9 | coolant on, on, off | coolant 2 and 1 on, all off | mist and flood on, all off | both |
| M19 | spindle stop | spindle stop at an angle | not known | `gost-20999-83` |

**Codes the sources know that revision 1 does not.** These are known codes,
with no effect unless the table says otherwise, for the complete tables of
`generic-iso`:

- In both: G4 (dwell), G43 (length offset), G54 to G59 (work offsets), G92
  (set position, no motion); M0 and M1 (program stop, optional stop), M6
  (tool change), M48 and M49 (overrides on and off).
- GOST 20999-83 only: G6 (parabolic interpolation), G8 and G9 (acceleration
  and deceleration), G33, G34, G35 (thread cutting at constant, rising and
  falling lead), G44 (negative length offset), G63 (tapping), G93 (inverse
  time feed), G96 and G97 (constant surface speed, revolutions per minute);
  M10 and M11 (clamp, unclamp), M58 and M59 (constant spindle speed off and
  on).
- NIST only: G10 (set coordinate data), G38.2 (probe), G49 (length offset
  off), G59.1 to G59.3, G61, G61.1, G64 (path control), G92.1 to G92.3, G93,
  G98 and G99 (return level of cycles); M60 (pallet change and stop).

**Questions this raises,** for the specification before a sourced revision is
written:

1. *Inverse time feed.* Both sources know G93, a feed mode the effects of
   D-1.4 cannot express; a G93 program's feeds are misread as feed per minute.
   A new effect `feed-inverse-time` (a new name, so allowed by D-1.4) would
   need a state for it (M-1.1) and a rule for path times, which nclex does not
   compute yet.
2. *Thread cutting and tapping.* G33 to G35 and G63 are motions in GOST
   20999-83 and stay modal; as known codes without effect, the state keeps the
   previous motion. A `cycle`-like effect for them, or an effect `thread`, is
   for the specification.
3. *Program stop.* GOST 20999-83 has M0 and M1 stop the spindle and the
   coolant until cycle start; NIST has them only pause the program. The state
   after M0 is the one before it in practice, so a sourced revision gives M0
   and M1 no effect.
4. *G73, G74, G76.* No source for `generic-iso` knows them. Keeping them (a
   debt) leaves programs as they read in 0.3; removing them makes those codes
   unknown in `generic-iso` and ends their cycle state there. The second is the
   correct one for a generic ISO control; it changes behaviour and needs the
   changelog.
5. *Initial state.* GOST 20999-83 recommends that the control start, and
   return after M2 and M30, in G1 (contouring), G17, G40, G80, G90, G94 and
   millimetres; NIST resets the same groups at program end. The initial state
   of nclex (M-2.2) agrees on G17, G40, G90 and G94 and leaves the motion
   mode and the units unknown, because a program cannot rely on a
   recommendation; that stays.
6. *Return to the initial state after M2/M30.* Both sources reset plane,
   distance, feed mode, compensation and motion mode at program end. nclex
   gives M2 and M30 only stop effects; a reset effect would matter only to
   text after the end of the program, which lint already reports.

Codes the sources leave to the control maker (GOST's "not assigned" and
"permanently not assigned") stay outside the complete tables of `generic-iso`:
a program that uses one is written for a particular control, and
`unknown-code` says so, which is its purpose.
