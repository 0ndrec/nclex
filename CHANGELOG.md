# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Diagnostic codes are part of the public API (see [docs/releasing.md](docs/releasing.md)).

## [Unreleased]

## [0.7.4] - 2026-12-31

Axis words that are not a move: the axes named beside a `G` code the dialect
does not know are unknown, and the centre in `G68` and `G51` no longer moves
the tool. Results change for programs with such codes: `State::position` may be
`None` where it was a wrong point, and path lengths and extents leave those
moves out. **`fanuc-mill` and `haas-mill` go to revision 6: a file based on
either is refused until its `base_revision` is 6.** No breaking changes
(`cargo semver-checks` against 0.7.3).

### Changed

- A code with a fraction (`G50.1`, `G68.2`) or above 65535 may have effects
  like any other (D-1.3), in `Dialect::with_code` and in files. Until now nclex
  refused them, so a shop could not say what the axis words of such a code are
  (#92). Only `cycle` still needs an integer code from 0 to 65535, and
  `DialectErrorKind::EffectOnCode` now tells that. A file that gives such a
  code an effect needs this version.
- `fanuc-mill` revision 6 and `haas-mill` revision 6: the axis words of `G68`
  (rotation) and `G51` (scaling) are the centre, no longer a move: both are
  `no-move` (#92). `fanuc-mill` also knows `G54.1`, an additional workpiece
  coordinate system, which was `unknown-code`, and its `G66`, the modal macro
  call, is `call`, as `G65`: its axis words are arguments. From FANUC's
  descriptions and handbook for the Series 0i-F. In `haas-mill`, from Haas's
  mill operator's manual of December 2025, the axes of `G31`, which moves until
  the probe signals, are unknown after it (`reference-return`), and so is every
  axis after `G47`, which engraves a text (`call`); it also knows `G110` to
  `G129`, the additional work offsets that `G154 P1` to `P20` select, which
  were `unknown-code`. A file based on either dialect is refused until its
  `base_revision` is 6; a file that adds one of these codes then has it in
  `[replace.G]`, or leaves it out.

### Fixed

- The axis words beside a `G` code that the dialect does not know, `G100 X0
  Y0`, are no longer taken as a move (M-2.6, C-31): they may be a centre or
  arguments, so the axes they name are unknown (`None`) until the next absolute
  move. Until now nclex put the tool at X0 Y0 and lint could report a right arc
  after it as `arc-radius-mismatch` (#92). This changes `State::position`, and
  path lengths no longer count such moves but give them as unmeasured. It holds
  only where lint gives `unknown-code`, so for a dialect whose table of `G`
  codes is complete; where the line has a motion of its own, `G0 G187 X5.`, the
  axis words are that motion's, as before. The remedy is to say in the dialect
  what the code does.

## [0.7.3] - 2026-12-29

Macro programs: a feed or speed given by an expression is unknown and no
longer the one before it, macro variables may have names, and Haas's `WH` is
read as `WHILE`. Two results change: `State::feed`, `speed` and `speed_limit`
are `None` after such a word, and lint no longer reports lines it misread. No
dialect revision changes, so files based on a built-in dialect load as they
are. No breaking changes (`cargo semver-checks` against 0.7.2).

### Added

- Variable names (D-1.9): `Dialect::variable_names`,
  `Dialect::with_variable_names`, the file key `variable_names`,
  `DialectErrorKind::InvalidVariableName` and
  `DialectErrorKind::RepeatedVariableName`. A dialect gives the names a macro
  variable may have without brackets, and the lexer then reads `#_OFSX=1.` and
  `X#_OFSXY5.`, which is `X#_OFSX` and `Y5.` (#86). No built-in dialect has
  any, so no revision changes, and a name that is not given is `bad-macro`, as
  before: nothing in the text says where it ends. A file with the key needs
  this version; one without it is written as before.

### Fixed

- An assignment to a variable with its name in brackets, `[#_ALM]=100`, is a
  macro statement in every dialect (L-4.6). Until now the lexer reported
  `unexpected-char` for the bracket and for most of what followed. Names in
  brackets elsewhere, `X[#_OFSX]`, `#[#_OFSX]=1.`, were read already (C-29).
- `WH [ #100 LT 6 ] DO1`, the short form of `WHILE` in Haas's documents, is a
  macro statement in every dialect (L-4.7). Until now lint reported two errors
  and three warnings on such a line. `WH` before anything but `[` is read as
  before (C-30).
- A feed or speed word with an expression makes the feed, the speed or the
  speed limit unknown (M-2.5): after `F100` and `F#1`, `State::feed` is
  `None`, as `State::tool` is after `T#1`. Until now it still gave 100,
  whatever the value of `#1`, and nothing told the caller (#85). The API is
  unchanged, but `feed`, `speed` and `speed_limit` now return `None` where a
  program gives them by a macro value; the next number makes them known again.
  nctab keeps the old value (C-27).
- `feed-missing` is no longer reported when the feed is given by an
  expression, or by a number out of range (N-4.6): in `F#1`, `G1 X1` a feed is
  in effect, though its value is unknown. The message, `feed move with no F
  word in effect`, was not true there. nctab reports it after an expression
  (C-28).

### Documentation

- A `G` or `M` word with an expression (`G#1`) changes no mode, whatever code
  the control reads there (M-2.5, `State`);
  `stats::Statistics::codes_left_out` counts such words. This is unchanged.
- The arguments of a macro call (`G65 P9010 F300 T5`) are read as ordinary
  words, a known limit that M-2.6 and the dialect guide now state. This is
  unchanged.

## [0.7.2] - 2026-12-24

Tool loads: the lines where a tool goes into the spindle, or to the cutting
position of a lathe's turret, each with its tool. Nothing else changes: no
dialect revision, and the state, lint and `tool_changes` give what they gave.
No breaking changes (`cargo semver-checks` against 0.7.1).

### Added

- `query::tool_loads` (`ToolLoad`, `ToolLoads`): the lines where a tool is
  loaded, each with its tool as the state gives it (S-3.5). A line loads
  with a code of `tool-change` (`M6`) where the dialect has one, and with a
  tool word on a lathe whose dialect has none; a line that loads the tool
  already loaded is not one. Unlike `tool_changes`, which is unchanged, a
  tool word that only selects the next tool (`G0 X0 T2` before `M6`) loads
  nothing.

## [0.7.1] - 2026-12-19

Axis clamps: the codes that engage and release the brake of a tilting table
or a rotary axis, the clamp of each axis in the state, and a lint warning for
a move of a clamped axis. Nothing changes under the built-in dialects: none
has the new effects, so no revision changes and lint reports nothing new
until a dialect gives them. No breaking changes (`cargo semver-checks`
against 0.7.0).

### Added

- The axis clamp group (D-1.4): `axis-clamp` and `axis-unclamp`
  (`Effect::AxisClamp(bool)`), for the codes that engage and release the
  brake of a tilting table or a rotary axis, such as `M10` and `M11` on many
  machines. A code with one names the axes it acts on, `clamp_axes` in
  dialect files and `Code::with_clamp_axes` in values (D-1.3, D-3.1); they
  are axes of the dialect (D-2.4), so `Dialect::with_axes` refuses to leave
  out one. New `DialectErrorKind`s: `ClampWithoutAxes`,
  `ClampAxesWithoutClamp`, `ClampAxisNotAxis`. No built-in dialect has the
  group, so no revision changes (D-5.1).
- `State::clamped`: each axis is clamped, unclamped or unknown (M-2.9),
  unknown at the start of a program and after a call.
- Lint `clamped-axis-moves`, a warning (N-7.6): a motion line moves an axis
  that is clamped before it and after it, as `B moves while clamped; M11
  unclamps it`. A line that writes an axis at its position moves nothing,
  and a line that clamps or unclamps and moves is not judged. Only under a
  dialect with a code of `axis-clamp`, so lint under the built-in dialects
  reports nothing new.

## [0.7.0] - 2026-12-16

The release candidate (milestone 7): the API as 1.0 will freeze it, and what
real programs showed missing. Dialects now say what the machine decides:
axis words that are not a move (a dwell, offsets, a macro call, a coordinate
system setting), incremental addresses and feed per revolution for Fanuc
lathes in the G code system A, word roles a control does not have, the tool
offset digits of the `T` word, and what the `S` word is (`G96`, `G97`,
`G50 S`). Built-in data comes from more primary documents: Haas's mill
manual, and FANUC's handbook and descriptions for the Series 0i-F. The
feature `sim` is named `state`, dialect files of 0.3 are no longer read, and
the enums that may grow are `#[non_exhaustive]`, checked by
`cargo semver-checks` in CI.

### Added

- Three effects for codes whose axis words are not a move, in dialect values
  and files (D-1.4, M-2.6): `no-move` (`Effect::NoMove`), arguments or
  settings such as the time of a dwell or offset values, so no axis moves;
  `call` (`Effect::Call`), a macro or subprogram call that nclex does not
  follow, so the axis words are its arguments and every axis position is
  unknown after the block; `set-position` (`Effect::SetPosition`), the axis
  words become the coordinates of the current position without a move. A
  line with one is not a motion line, so lint and the path lengths leave it
  out (M-2.7). They join `reference-return` in a group now named axis words,
  in the message of `modal-group-conflict` too, and `axis-words-conflict`
  also reports a feed motion beside one of them (N-7.2).
- Incremental addresses (D-1.7): a dialect may give an axis a second
  address whose words move it by their value whatever the distance mode, as
  `U` and `W` move `X` and `Z` on a lathe in FANUC's G code system A.
  `Dialect::incremental_addresses`, `Dialect::incremental_axis` and
  `Dialect::with_incremental_addresses`, the file key `incremental_addresses`
  (`{ X = "U", Z = "W" }`), and `DialectErrorKind::NotAnAxis` for an
  incremental address of a letter that is not an axis. Their words are axis
  words: they make a motion line (L-6.3), move the state's positions (M-2.6)
  and count for `axis-words-conflict` (N-7.2). A file without the key, as
  every file of 0.6, has none.
- The default feed mode (D-1.1, M-2.2): `Dialect::default_feed_mode`,
  `Dialect::with_default_feed_mode` and the file key `default_feed_mode`
  (`"per-minute"` or `"per-revolution"`), the feed mode of the lines before
  the first code that sets one; per minute, as before, when a file leaves
  the key out.
- A canned cycle whose code has an effect of the axis-words group gives it
  to the later lines of the cycle that have no such code (M-2.5): their axis
  words are read as the first line's. No dialect of 0.6 has such a cycle.
- A word role may have no address (M-1.2), for a control without such a
  word, as a Fanuc lathe takes its offset number from the `T` word: `""` in
  `[words]`, and `None` for `Dialect::with_address`. Its letter is free for
  another role, its value stays unknown, and the lint rules about it are done
  (N-4): `comp-without-offset`, `length-comp-without-offset`,
  `speed-without-spindle`, `feed-missing` and `tool-not-changed`.
- The speed group of effects (D-1.4, M-2.5), which says what the speed word
  is: `speed-rpm` (`Effect::SpeedMode(SpeedMode::Rpm)`, `G97`), revolutions
  per minute; `speed-surface` (`SpeedMode::Surface`, `G96`), a surface speed
  that the control keeps by changing the spindle speed; `speed-limit`
  (`Effect::SpeedLimit`), in its block only, the highest spindle speed
  allowed (`G50 S3000` on a Fanuc lathe, `G92 S4000` on a machining centre).
  The state keeps the speed mode and the speed limit (`State::speed_mode`,
  `State::speed_limit`); a program starts in revolutions per minute, and a
  line that changes the mode without a speed leaves the speed unknown. The
  range of speeds leaves out the limits (T-2.3), `speed-without-spindle`
  says nothing about them (N-4.4), and `MotionStatistics::speed_moves_in`
  counts the motion lines in each mode (T-3.4).
- Tool offset digits (D-1.8): how many of the lowest digits of a tool word
  are the offset number, 1 to 3, as a parameter of a Fanuc lathe sets it.
  `Dialect::tool_offset_digits`, `Dialect::with_tool_offset_digits`, the
  file key `tool_offset_digits` and `DialectErrorKind::InvalidToolOffsetDigits`.
  With 2, `T0303` sets tool 3 and both offsets to 3 (M-2.5), the statistics
  name tool 3 (T-2.2), and `T0303` then `T0304` is one tool change (S-3.1).
  No built-in dialect has them: a file based on `fanuc-turn` gives the
  machine's.
- A line in which an axis other than `X`, `Y` and `Z` moves, a rotary axis
  or one beside them, is not measured, with the reason `Reason::Axis`
  (M-4.2): its share of the path depends on the machine. Such a line was
  measured by `X`, `Y` and `Z` alone, so that a turn of `A` added nothing.

### Changed

- **Breaking:** `Dialect::address` returns `Option<char>`, `None` for a role
  without an address; `Dialect::with_address` takes `impl Into<Option<char>>`,
  so a `char` still works. `WordRole::ALL` is a slice, `&'static [WordRole]`,
  so that a later role does not change its type. `[words]` still has all
  five keys.
- **Breaking:** the feature `sim` is named `state`, with no alias, as it
  gives the modal state and path lengths, not a simulation:
  `cargo add nclex --features state`; `lint` enables `state`.
- **Breaking:** `FeedMode`, `LengthCompensation`, `Spindle` and
  `path::Measure` are `#[non_exhaustive]`, so that a later version may add
  inverse-time feed (`G93`), tool centre point control (`G43.4`), a spindle
  state or a kind of move without breaking code; a `match` on them needs a
  `_` arm. The enums whose values are fixed (`Plane`, `Units`, `Distance`,
  `Compensation`, `ColumnUnit`, `Category` and the severities) stay
  exhaustive.
- The example `convert_dialect` writes a file of format 2 in the complete
  form, which freezes a file based on a built-in dialect (D-8.1).
- `haas-mill` revision 5: its `M` codes come from Haas's mill operator's
  manual for the Next Generation Control, chapter 18 and the page of each
  code (D-5.1); its `G` codes are unchanged. `M10` and `M11` engage and
  release the fourth axis brake, `M12` and `M13` the fifth: revision 4 knew
  only `M11` and `M12`, as the tool unclamp and clamp. `M6` and `M16` change
  the tool, stop the spindle and switch the coolant off; `M30` also switches
  the coolant off; `M2` only ends the program; `M89` stops the spindle;
  `M199` ends the program; all 87 `M` codes of the manual are known, the
  others without effect, and a block has at most one `M` word, as the manual
  says. A file
  based on `haas-mill` revision 4 is refused until it names revision 5. The
  codes without a source fall from 311 to 282.
- `fanuc-mill` revision 5, `fanuc-turn` revision 5, `siemens-iso` revision 5,
  `generic-iso` revision 6, and `haas-mill` in its revision 5: the radius
  tolerance of `I J K` arcs is 0.003 mm and 0.0003 in, where it was 0.001 and
  0.0001 (N-1.4). Rounding end points and centres to 3 decimals in
  millimetres, or 4 in inches, can make the start and end radii differ by up
  to 2.83 steps of the last decimal, which a control accepts; the old
  tolerance reported such arcs as `arc-radius-mismatch`. `Dialect::new`,
  `Dialect::default` and nctab's profiles under the adapter take the same
  tolerance; a dialect file states its own. Files based on the revisions of
  0.6 are refused until they name the new ones.
- `fanuc-mill` in its revision 5: `G4`, `G10` and `G52` are `no-move`,
  `G65` is `call` and `G92` is `set-position`, from FANUC's operation and
  maintenance handbook (B-64607EN/01) and descriptions (B-64602EN/01) for the
  Series 0i-F; `G4 X2.`, `G10 L2 P1 X100.` and `G65 P9810 X10.` no longer move
  the axes to their words, and `G92 X0 Y0` makes the current position zero
  without a move. `haas-mill` in its revision 5 gives the same codes the same
  effects from Haas's page for each code. The codes without a source fall
  from 282 to 272.
- `fanuc-turn` in its revision 5 follows FANUC's G code system A, from the
  handbook and descriptions for the Series 0i-F (D-5.1): `U`, `W` and `V`
  are the incremental addresses of `X`, `Z` and `Y`, no longer axes; a
  program starts in feed per revolution; `G90`, `G92` and `G94` are the
  turning, threading and end face cycles, `cycle` and `no-move`, so no line
  of such a cycle changes the positions, as the tool ends each pass at the
  start point; `G98` and `G99` set feed per minute and per revolution;
  `G91`, `G95` and `G86` are unknown; `G70` is `no-move` and `G71` to `G76`
  are `call`; `G4`, `G10` and `G52` are `no-move`, `G65` is `call` and `G50`
  is `set-position`. `H` is the incremental address of `C`, and the lathe
  has no radius-offset and no length-offset word: the `T` word gives the
  offset number, as in `T0303` (descriptions, section 8.1); revision 4 had
  `D` and `H`, as nctab's profile has. Every `G` code has its source; the
  `M` codes are those of revision 4. `X` is read as written, whether the
  machine programs it as a diameter or not. The codes without a source fall
  from 272 to 219.
- The speed group in the data: `G96` is `speed-surface` and `G97` is
  `speed-rpm` in `fanuc-mill`, `fanuc-turn` and `generic-iso`, and `G92` of
  `fanuc-mill` and `G50` of `fanuc-turn` also have `speed-limit` (FANUC's
  handbook, tables 3.1 and 3.2, and descriptions, section 7.13; GOST
  20999-83). `fanuc-mill` did not know `G96` and `G97`, and the others knew
  them without effect.
- The message of `arc-radius-mismatch` names the tolerance and gives the
  difference with one decimal more than the tolerance has, at least 4:
  `start and end radii differ by 0.0031, more than the tolerance 0.003`; in
  inches, `0.00031` against `0.0003` (N-5.1, step 8).

### Removed

- **Breaking:** dialect files without `format`, the form of 0.3 deprecated
  in 0.4, are refused (D-3.6), with a message that says where each such
  file is read. Convert a file of 0.3 once with the example of nclex 0.6,
  which writes it in format 2:

  ```bash
  git clone --branch v0.6.0 https://github.com/0ndrec/nclex
  cd nclex
  cargo run --example convert_dialect --features serde -- /path/to/shop.toml
  ```

  nctab's profiles are read with `dialect::nctab::Profile`, as before.

### Performance

- The state walk, the path lengths and the queries take about as long as in
  0.6.0, although every line now also follows the speed mode and the axes
  other than `X`, `Y` and `Z`. A path length looks only at the axes its line
  wrote: scanning every axis of the dialect made it a third slower. On the
  100 000-block CAM program, walking every line's state takes about 21 ms
  (0.6.0: 20 ms), the path lengths of all its moves about 31 ms (31 ms);
  100 000 arcs about 80 ms (78 ms) (`cargo bench`, x86-64 desktop, Windows,
  Rust 1.100).

## [0.6.0] - 2026-12-14

Foundations for tools (milestone 6): what editors, checkers and viewers built
on nclex need around the program store. Positions as editors count them, in
bytes, characters or UTF-16 code units, and the token at an offset; a state
index that keeps its snapshots across edits and notices a program it was not
used with; the line where each program number starts; and statistics in one
pass, which also say what they leave out: words written with expressions, and
totals that mix millimetres and inches.

### Added

- Positions as editors count them (P-6): `Program::position` turns a byte
  offset into a line and a column, and `Program::offset` turns them back, the
  column in bytes, characters or UTF-16 code units (`ColumnUnit`), the three
  position encodings of the Language Server Protocol. A source that ends with
  a terminator has one more position line, the empty line an editor shows;
  there is no position between the `\r` and the `\n` of a `\r\n`, and a
  column past the end of a line is its end.
- `Program::token_at`: the token that contains a byte offset, with its line
  (P-6.6).
- `Line::source_span` and `Match::source_span`: token and match spans in the
  source, where they were only relative to their line (P-6.5).
- `StateIndex::states_in`: the walk of `states_in` over a range of lines,
  starting from the index's nearest snapshot rather than from line 0 (M-3.6).
- `query::program_index` (S-3.4): the lines that start a program, those whose
  first `O` word has an integer value, found in one pass, and the line of each
  program number in O(log n), so that a caller finds the target of a call such
  as `M98 P1000` or `G65 P1000` without scanning the program again. Which
  words call a program stays the caller's to say.
- `stats` (T-1 to T-3): statistics of a program in one pass, as plain values.
  `statistics(lines)` gives the lines by kind and by terminator, each G and M
  code used with its number of uses, the tools in the order they are named,
  the least and greatest feed and speed written, and the number of these
  words left out because their value is an expression (`F#1`) or not an
  integer tool. With feature `sim`, `motion_statistics(program, digits)` gives
  the least and greatest known position of each axis at the ends of lines,
  the path lengths, and the motion lines in each of the units and feed modes,
  which show whether the totals mix millimetres and inches. Both can
  be gathered line by line (`Statistics::add`, `MotionStatistics::add`), so
  one walk of the states gives both.

### Changed

- The state index keeps its snapshots across edits (M-3.3). `update` keeps
  those above an edit, forgets those inside it and moves those below it; the
  first walk that reaches a moved snapshot checks it, so that an edit whose
  effect ends, such as a feed that a later line sets again, keeps every
  snapshot after it. Until now an edit forgot every snapshot below it. On a
  program of 1.15 million lines, 300 edits each followed by a state took 4 to
  7 times less time.
- The state index notices a program it was not used with, or one edited
  without `update`, and starts over, where it gave states of the text it last
  saw (M-3.5). Every program carries a stamp for this, which a clone keeps and
  every edit renews; a `Change` records the stamps before and after it, and a
  change that does not follow the last one the index knows also makes it start
  over. Calling `invalidate` after an edit, instead of `update`, still gives
  the right states, but no longer keeps the snapshots above the edit: the
  index sees the new stamp and starts over.

## [0.5.0] - 2026-12-12

Dialect data (milestone 5): `generic-iso` now comes from public documents,
NIST RS274NGC v3 and GOST 20999-83, every code with its source, and the data
files of the built-in dialects record which codes still have none. Three lint
rules go beyond nctab: an arc of zero radius, more `M` codes in a block than
the dialect allows, and a number without a decimal point on the addresses a
dialect names. Fanuc lathes' G code system A and a Haas lathe dialect wait
past 1.0, as no source for them could be read; `fanuc-turn` keeps `G90` and
`G91` as distance modes.

### Added

- Lint rule `ZeroRadiusArc` (N-7.3), built in, in the modal category: a
  warning `arc-zero-radius` for an arc with centre words whose centre is its
  start or end point while its radii agree, such as `G2 X10 Y0 I0 J0` from
  X10 Y0, the one arc that `ArcProblems` lets through.
- The M codes a block may have (D-1.5): `Dialect::max_m_codes` and
  `with_max_m_codes`, and the key `max_m_codes` in dialect files, which a
  complete file may leave out for no limit and which is written only when
  there is one. Lint rule `TooManyMCodes` (N-7.4), built in, in the structure
  category: an error `too-many-m-codes` for a block with more `M` words than
  that. `generic-iso`, and so `Dialect::new`, allows four, from NIST
  RS274NGC v3; the other built-in dialects, nctab's profiles and the files of
  0.3 have no limit.
- The addresses of an implied decimal point (D-1.6), on which the control
  reads a number without a point in its least input increment:
  `Dialect::implied_point` and `with_implied_point`, the error kind
  `DialectErrorKind::ImpliedPointOnCode`, and the key `implied_point` in
  dialect files, which a complete file may leave out and which is written
  only when it names an address. Lint rule `ImpliedPoint` (N-7.5), built in,
  in the syntax category: a warning `number-without-point` for each such
  number other than zero. No built-in dialect names an address, so the rule
  judges nothing until a dialect of your own does.

### Changed

- `generic-iso` revision 5: every code comes from a public document, NIST
  RS274NGC v3 first and GOST 20999-83 for the codes NIST does not have
  (D-5.1). `G73`, `G74` and `G76` are no longer known, as no source has them;
  `M6` also stops the spindle, and `M2` and `M30` also switch the coolant off;
  `G8`, `G9`, `G55` to `G59`, `G59.1` to `G59.3`, `G61`, `G61.1`, `G64`, `G96`
  to `G99`, `M10`, `M11`, `M48`, `M49`, `M58`, `M59` and `M60` are known,
  without effect, and a block has at most four `M` words. `Dialect::new` and
  `Dialect::default` take these codes and that limit. A file based on
  `generic-iso` revision 4 is refused until it names revision 5.
  The codes without a source fall from 359 to 311.
- The data files of the built-in dialects name a `source` only for a code with
  a document behind it. The 359 codes that come from nctab's profiles have
  none, where they had the identifier `nctab`; the test counts them, and the
  count only goes down (D-5.2). The dialects themselves are unchanged and keep
  revision 4.
- A release raises the revision of a built-in dialect it changes by one,
  however many changes went into it, so a file based on a built-in dialect
  follows at most once a release; a change to sources or layout alone raises
  none. CI compares the data files with the last release (D-5.3).

## [0.4.0] - 2026-12-11

Lint (milestone 4, feature `lint`) and dialect files of format 2 (feature
`serde`): what a control would refuse in a program, or what is probably a
mistake, in 24 codes of three categories (syntax, structure, modal), checked
against nctab's check. Every meaning now comes from the dialect: no G or M
code is read by its number, so a control of one's own needs data, not a change
to nclex ([dialect guide](docs/dialects.md)). The API of 0.3 breaks where
marked **Breaking** below; dialect files of 0.3 keep loading, deprecated, and
convert with the example `convert_dialect`.

### Added

- Dialects hold codes as in the [dialect specification](docs/spec/dialect.md)
  (D-1): a known code has any number of effects, at most one of each group,
  and an optional description. `Dialect::code`, `Dialect::codes`,
  `Dialect::with_code` and `Dialect::without_code` read and change them;
  `Code` and `Effects` are the new types. Codes with a fraction (`G54.1`) can
  be known, without effects.
- A code applies all its effects to the state: `M30` can stop the spindle and
  the coolant at once.
- Complete code tables (`has_complete_table`, `with_complete_table`) and the
  radius tolerance (`radius_tolerance`, `with_radius_tolerance`), for lint.
- Tolerances for each unit system (M-1.5, N-1.4): an arc is judged, in paths
  and in lint, with the arc and radius tolerances of its line's units. The
  built-in dialects have 0.002 and 0.001 in millimetres, as before, and
  0.0002 and 0.0001 in inches, as inch programs are written with one decimal
  more. Format 2 has one key per unit system: `arc_tolerance_mm`,
  `arc_tolerance_inch`, `radius_tolerance_mm`, `radius_tolerance_inch`.
- Effects for tool length compensation (`length-comp-off`,
  `length-comp-positive`, `length-comp-negative`: `Effect::LengthCompensation`
  with the new `modal::LengthCompensation`), which the state follows
  (`State::length_compensation`), and for the tool change and the program end
  (`tool-change`, `program-end`: `Effect::ToolChange`, `Effect::ProgramEnd`),
  which change no state and which lint reads (D-1.4, M-1.1). A dialect changes
  tools by the codes with the effect `tool-change`, and by nothing else.
- Default units and plane of a dialect (D-1.1): `Dialect::default_units`,
  `Dialect::default_plane`, `with_default_units`, `with_default_plane`, and
  the keys `default_units` (`"mm"`, `"inch"`) and `default_plane` (`"xy"`,
  `"zx"`, `"yz"`) of format 2, required in the complete form. The lines
  before the first code that sets the units or the plane are in the
  dialect's (M-2.2); the initial state reads no code, `G17` included, so a
  lathe starts in its own plane.
- What a code does is its effects alone (goal G4): lint's rules read the
  effects of a line's codes and never a `G` or `M` code by its number; their
  messages name the dialect's own codes (N-1.5: `G43/G44 without an H word`,
  `no M02 or M30 in the program`, `T word without M06 before the next
  motion`); a rule that asks for an effect no code of the dialect has does not
  run. A test moves every code of the built-in dialects and of the test
  programs to other numbers and requires the same states, diagnostics and
  query results.
- Dialect files of format 2 (D-3, D-4): `format = 2` and either every field
  of the dialect (complete form) or a built-in dialect named by `base` and
  `base_revision`, with only what differs (`add`, `replace`, `remove`, and
  fields that replace the base's value whole). Codes are keyed by their value
  in shortest form (`"1"`, `"54.1"`) with their effects by name (`"rapid"`,
  `"spindle-stop"`, …) and an optional description; decimals are strings.
  Every ambiguous or contradictory file is refused with a message that names
  the key and the fix; a file based on another revision of its base than the
  current one is refused and points to this changelog.
- The built-in dialects are defined by data files in the repository,
  `data/dialects/<name>.toml`, with a source for every code
  (`data/sources.toml`) and a revision (D-5); `Dialect::built_in_revision`
  tells it. A test keeps each built-in dialect equal to its file, and CI
  refuses a change to a file that does not raise its revision.
- `dialect::nctab` (feature `serde`) reads nctab's machine profiles into
  dialects, as nctab 0.2.1 reads them (D-6): `id` and `label` required, nctab's
  defaults, unknown keys refused; `gcodes` and `mcodes` become known codes with
  their descriptions and complete tables; `planes`, `absolute` and
  `incremental` give effects; `toolchange_patterns` give `M6` the effect
  `tool-change` when one names `M06`; `units`, which nctab reads and does not
  use, gives the default units, and the plane `planes` give `G17` the default
  plane; and the codes nctab reads by their numbers whatever the profile says
  (M-1.1, `G43`, `M30`, …) get their effects in every profile. The
  differential test now reads its dialects from nctab's profiles with it;
  where nctab's state has no units yet, nclex's has the default units (C-19).
- `lint` (feature `lint`, which enables `sim`), as in sections 2 and 3 of the
  [lint specification](docs/spec/lint.md): `lint(&program)` walks the states
  of a program once and shows every rule each line and its state, then the
  last line once more as the end (N-2.2). `Lint` chooses the rules
  (`Lint::new`, `Lint::empty`, `with_rule`) and the codes to report (`only`,
  N-2.4); `Summary` gives the diagnostics sorted by line, severity and code
  (N-2.3) and the counts of errors, warnings and infos (N-2.5). The `Rule`
  trait lets callers add their own rules. The rules of lines and blocks
  (N-3): `ParseIssues` (`unclosed-comment`, `word-no-value`, `bad-macro`,
  `unexpected-char`, `number-out-of-range`), `DuplicateAddress`
  (`duplicate-address`) and `UnknownCode` (`unknown-code`).
- The modal rules of lint (section 4 of the
  [lint specification](docs/spec/lint.md)), run by default after those of
  lines and blocks: `CompWithoutOffset` (`comp-without-offset`),
  `LengthCompWithoutOffset` (`length-comp-without-offset`),
  `CuttingWithoutSpindle` (`cutting-without-spindle`), `SpeedWithoutSpindle`
  (`speed-without-spindle`), `IncrementalNotRestored`
  (`incremental-not-restored`), `FeedMissing` (`feed-missing`),
  `ToolNotChanged` (`tool-not-changed`), `MissingProgramEnd`
  (`missing-program-end`), `MissingDelimiter` (`missing-delimiter`) and
  `CycleWithoutCancel` (`cycle-without-cancel`).
- The arc rule of lint, `ArcProblems` (section 5 of the
  [lint specification](docs/spec/lint.md)), run by default before
  `CycleWithoutCancel`: at most one error per arc line, `arc-r-and-ijk`,
  `arc-no-center`, `arc-r-full-circle`, `arc-r-too-small` or
  `arc-radius-mismatch`. `R` arcs use the dialect's arc tolerance (N-6.3); the
  radii of an `I J K` arc are compared with the radius tolerance exactly, and
  their difference is rounded exactly (N-6.4).
- With the `serde` feature, `Diagnostic::in_program` pairs a lint diagnostic
  with its program; the pair (`InProgram`) serialises to nctab's fields
  `line`, `severity`, `code`, `message`, `block` and `text` (N-2.6).
- Lint in the differential test: nctab's check on the corpus and 600 generated
  programs under five profiles, every diagnostic with its serialised fields,
  in order; the only differences are those of C-4 and N-6.9. Fuzz target
  `lint`: lint never panics, sorts and counts as specified, and choosing codes
  reports exactly those; run in CI with the other targets.
- Lint rule `ModalGroupConflict` (N-7.1), built in: a warning
  `modal-group-conflict` for two `G` codes of a line with different effects of
  one modal group (`G0 G1`, `G90 G91`, `G43 G49`), which controls treat
  differently;
  `G80` beside a motion code is no conflict. The first rule beyond nctab; the
  differential test leaves its code out.
- Lint rule `AxisWordsConflict` (N-7.2), built in: a warning
  `axis-words-conflict` for a feed motion or a canned cycle and a reference
  return in one block with axis words (`G1 G28 Z0`), where controls differ in
  which code moves the axes. A rapid beside a reference return
  (`G91 G0 G28 Z0`, as posts write it) is no conflict.
- Cost test of lint (N-2.7), in CI in a release build: at most 2.5 times the
  walk, and each built-in rule alone within its budget, on generated programs
  that include one where no rule is done early.
- Lint categories (N-2.8 of the [lint specification](docs/spec/lint.md)):
  every rule is `syntax` (how a line is written), `structure` (what the words
  of a block mean together and which blocks the program has, without the
  modal state) or `modal` (the modal state of lines, arcs included), and its
  codes have its category. New are `Category`; `Rule::category`, required,
  so that a rule of one's own gives its category; `Diagnostic::category`; and
  `Lint::only_in`, which chooses categories as `Lint::only` chooses codes.
  With both, a diagnostic is reported when its code and its category are both
  chosen. The serialised form keeps nctab's fields. The fuzz target `lint`
  checks one category per code and the choice of categories.

### Changed

- One `Severity` for the diagnostics of the lexer and of lint (lexical § 7,
  N-2.1): `lex::Severity` gains `Info`, `as_str` and `Display`, and is no
  longer `#[non_exhaustive]`, as there are three severities and no others;
  `lint::Severity` is the same type. The lexer still reports only warnings.

- Lint is about 2.1 to 2.5 times faster: the rules read each line's words from
  the walk's own pass over its tokens instead of passes of their own, and the
  unknown-code rule keeps the dialect's answers for whole codes.
  It now takes at most 2.5 times the walk on the benchmark programs (N-2.7),
  about 1.7 to 2 times on them, with arcs judged exactly.
- A dialect's program delimiters and other sets of characters are listed
  from their bits, without testing every ASCII byte.
- **Breaking:** `Dialect::arc_tolerance` and `with_arc_tolerance` take the
  units (`arc_tolerance(Units::Inch)`), and so do `radius_tolerance` and
  `with_radius_tolerance`; `Dialect::ARC_TOLERANCE` is removed. In inches the
  built-in arc tolerance is 0.0002, where 0.3 accepted 0.002 in any units.
- **Breaking:** `State::units` returns `Units`, no longer an `Option`: before
  the first `G20` or `G21` the units are the dialect's default units (M-2.2).
  The initial plane is the dialect's default plane, no longer that of `G17`.
- The line kinds (L-6.3) and `query::motion_mode_lines` (S-3.2) take the
  motion codes from the dialect: a `G` word whose code has the effect `rapid`,
  `linear`, `arc-cw` or `arc-ccw`. In the built-in dialects these are still
  `G0` to `G3`.
- **Breaking:** `Dialect::new` checks the name (D-1.2: 1 to 64 characters,
  lower-case letters, digits and `-`, starting with a letter; not the name of
  a built-in dialect) and returns a `Result`.
- **Breaking:** `Dialect::effects(address, code)` returns the `Effects` of one
  code. `Dialect::effect`, the old `Dialect::effects()` iterator,
  `with_effect` and `without_effects` are removed: use `effects`, `codes`,
  `with_code` and `without_code`.
- **Breaking:** the builders refuse an inconsistent dialect (D-2):
  `ConflictingRole` when a letter is used twice among the block address, the
  axes, the word addresses and the fixed addresses `G M O I J K R`;
  `RepeatedItem` for a repeated axis or program delimiter. A builder takes
  the dialect by value, so on an error the caller keeps no dialect, and no
  inconsistent one is ever made.
- New `DialectErrorKind` variants for the rules above and for codes
  (`InvalidName`, `ReservedName`, `InvalidCode`, `UnknownCode`,
  `EffectOnCode`, `ConflictingEffects`, `RepeatedEffect`,
  `InvalidDescription`, `InvalidRadiusTolerance`).
- The built-in dialects know the codes of nctab's profile of the same name
  besides those with an effect, and both their tables are complete; the
  effects are those of 0.3. Their data is revision 1, all of it with the
  source `nctab`, which research replaces in later revisions:
  - `fanuc-mill` revision 1: 59 G codes, 14 M codes.
  - `fanuc-turn` revision 1: 53 G codes, 17 M codes; `M6` is not known, as
    tools change by the `T` word.
  - `haas-mill` revision 1: 66 G codes, 29 M codes.
  - `siemens-iso` revision 1: 58 G codes, 15 M codes.
  - `generic-iso` revision 1: 36 G codes, 12 M codes. `Dialect::new` starts
    from these tables.

  Revision 2, the first released (D-5.3), gives the codes the dialects know
  the effects of the tool change, the program end and length compensation;
  it adds no code:
  - `fanuc-mill` revision 2: `program-end` for `M2` and `M30`, `tool-change`
    for `M6`, length compensation for `G43`, `G44` and `G49`.
  - `fanuc-turn` revision 2: `program-end` for `M2` and `M30`. It knows
    neither `M6` nor `G43`, `G44` and `G49`: no code changes tools, and
    `tool-not-changed` does not run.
  - `haas-mill` revision 2: `program-end` for `M2` and `M30`, `tool-change`
    for `M6`, length compensation for `G43`, `G44` and `G49`.
  - `siemens-iso` revision 2: `program-end` for `M2` and `M30`, `tool-change`
    for `M6`; it knows none of `G43`, `G44` and `G49`.
  - `generic-iso` revision 2: `program-end` for `M2` and `M30`, `tool-change`
    for `M6`, length compensation for `G43` and `G49`; it does not know
    `G44`.

  Revision 3 gives each dialect its default units and plane, which 0.3 left
  unknown and took from `G17`; it changes no code:
  - `fanuc-mill` revision 3: millimetres, the plane XY.
  - `fanuc-turn` revision 3: millimetres, the plane ZX of a lathe.
  - `haas-mill` revision 3: millimetres, the plane XY. nctab's profile says
    inches; read with the adapter, it still starts in inches.
  - `siemens-iso` revision 3: millimetres, the plane XY.
  - `generic-iso` revision 3: millimetres, the plane XY.

  Revision 4 gives each dialect its tolerances for each unit system, the same
  in all five; it changes no code:
  - `fanuc-mill` revision 4: arc tolerance 0.002 mm and 0.0002 in, radius
    tolerance 0.001 mm and 0.0001 in.
  - `fanuc-turn` revision 4: the same tolerances.
  - `haas-mill` revision 4: the same tolerances.
  - `siemens-iso` revision 4: the same tolerances.
  - `generic-iso` revision 4: the same tolerances.
- **Breaking:** a dialect is written in the complete form of format 2 (D-3.5),
  every field and every code, keys in a fixed order, so that equal dialects
  give the same text. A dialect whose name a file cannot take (a built-in
  dialect, or one read under such a name from a file of 0.3) is written but
  not read back until it is renamed.
- **Breaking:** files without `format`, the form of 0.3, are read by the nctab
  adapter (D-3.6) as 0.3 read them: `id` is any text, `label` optional,
  `arc_tolerance` a number or a string, the axes `X Y Z A B C U V W` by
  default. A key nclex does not know is refused, as announced in 0.3.1; a key
  of format 2 is told that the file lacks `format = 2`. `gcodes` and `mcodes`,
  ignored in 0.3, now give the dialect's codes and complete tables, and
  `units`, also ignored, the units of the lines before `G20` or `G21`
  (millimetres when it is not given), which 0.3 left unknown. `arc_tolerance`
  is the arc tolerance in both unit systems, as 0.3 had one in program units;
  without it, the built-in tolerances apply, 0.0002 in inches.

### Deprecated

- Dialect files without `format` (the form of 0.3). They keep loading until
  1.0; reading one and writing the dialect converts it to format 2. The
  example `convert_dialect` converts one file, writing `<name>.format2.toml`
  next to it; it never changes the original or overwrites a file:

  ```sh
  cargo run --example convert_dialect --features serde -- shop.toml
  ```

  A dialect whose name a file of format 2 cannot take (one outside D-1.2, or
  a built-in dialect's) is not converted until `id` is given a name of its
  own.

### Documentation

- The roadmap is narrowed to what 1.0 needs, with reliability and simplicity
  before features: the lexer, the program store, dialects, queries, modal
  state, path lengths and lint, whose rules fall into three categories
  (syntax, structure, modal). The machine model, transforms (`edit`), diff,
  cycle time and the move to Rust 1.100 and nalgebra are dropped and listed as
  non-goals; Python bindings move to the possibilities after 1.0. Goal G4 adds
  that no G or M code is read by its number, so that a control of one's own
  needs only data.
- [Dialects: a guide](docs/dialects.md): making a dialect from a file based on
  a built-in one, from a complete file or in code; every key and effect;
  checking it on a program; converting files of 0.3 and reading nctab's
  profiles. Its Rust examples run as doctests, and a test loads its dialect
  files. The README's dialect file is now in format 2, and its list of
  documents names the dialect and lint specifications.

## [0.3.1] - 2026-12-07

Preparation for the dialect files of 0.4 (format 2): files of 0.3 keep loading
in 0.4, except that a key nclex does not know will be refused, as nctab refuses
it. See the [dialect specification](docs/spec/dialect.md). No API changes.

### Changed

- A dialect file with the key `format` is refused with a message that it is a
  file of format 2, read by nclex 0.4 and later. Before, it failed on a missing
  `id`, or loaded with the key ignored when it had one.

### Documentation

- Every public item has an example that runs as a doctest; CI refuses an item
  without one (rustdoc's `missing-doc-code-examples` lint, on nightly).
- Specifications of lint (milestone 4) and of dialects: the file form of 0.4,
  the files it refuses, and built-in dialects as sourced, revised data.
- Research behind the built-in code tables: `generic-iso` checked code by code
  against GOST 20999-83 and the NIST RS274NGC interpreter.

## [0.3.0] - 2026-12-06

Modal state and path lengths (milestone 3, feature `sim`): the state of the
control at every line of a program, and the length of every move, checked line
by line against nctab. Without `sim` the crate still has no runtime
dependencies.

### Added

- `modal` module: the effects of G and M codes (motion modes, planes, distance
  mode, cutter compensation, units, feed mode, reference return, spindle,
  coolant).
- Dialects map G and M codes to effects (`Dialect::effect`, `effects`,
  `with_effect`), name the tool, offset, feed and speed addresses
  (`Dialect::address`, `with_address`, `WordRole`) and say whether arc centres
  are absolute (`absolute_arc_centres`). The built-in dialects follow nctab.
- Dialect files read and write nctab's `planes`, `absolute`, `incremental`,
  `tool_word`, `radius_comp`, `length_comp`, `feed`, `spindle` and
  `arc_center_absolute` keys.
- `DialectErrorKind::InvalidCodeAddress`.
- Feature `sim` and module `state`: the modal state of every line of a program
  (motion mode, plane, distance mode, compensation, units, feed mode, tool and
  offsets, feed, speed, spindle, coolant, and the start and end position of each
  axis), walked with `states` and `states_in` without allocating per line.
  Checked line by line against nctab's state walk.
- `state::StateIndex`: the state of any line from the nearest snapshot (every
  256 lines by default), kept valid across edits by forgetting only the
  snapshots below the first changed line.
- `Decimal::checked_add`.
- Module `path` (feature `sim`): the length of every motion line (`measure`,
  `segments`) and of a program's path (`path_lengths`, `PathLengths`), rapid,
  linear and arc (helical included) apart, with the reason a line could not be
  measured (`Reason`). Square roots are exact; arc centres from `R` and sweeps
  repeat nctab's float steps with `libm`'s `atan2`, so results are the same on
  every platform. Checked line by line against nctab's `PathMeter`.
- Dependency `libm` (MIT, pure Rust), only with the `sim` feature.
- Arc tolerance of dialects (`Dialect::arc_tolerance`, `with_arc_tolerance`,
  `Dialect::ARC_TOLERANCE`, `DialectErrorKind::InvalidArcTolerance`, file key
  `arc_tolerance`): an `R` arc whose half chord exceeds `|R|` by at most the
  tolerance, as when CAM rounds the end points, is measured as a half circle
  instead of not at all. The built-in dialects accept 0.002; 0 measures what
  nctab measures. The check is exact. A deliberate difference from nctab
  (C-15).
- Fuzz target `path`: the state walk, the state index and path geometry never
  panic, agree with one another and add up; run in CI with the other targets.

### Changed

- The state walk reads each line's packed tokens directly: one pass for the
  line's kind and one over its words, without decoding token texts. Walking
  100k CAM blocks takes about 15 ms instead of 25.7 ms (local benchmark); the
  previous walk is kept in the tests as the reference it must equal.
- Path lengths keep sums of squares in 128 bits while they fit, and read the
  `R I J K` words from packed tokens.
- `Decimal::to_f64` converts without formatting when the mantissa and the power
  of ten are exact in `f64` (the result is unchanged: correctly rounded).
- The message of `DialectErrorKind::InvalidAddress` no longer says
  "block-number address", as the error now covers every address a dialect
  names.

### Documentation

- `docs/compatibility.md`: what the differential test compares with nctab, and
  every difference from it, each with a stable identifier.
- State specification section 4 (geometry) is normative; the geometry research
  note records why the `R` centre and the sweep follow nctab's float steps.
- README: an example of the state walk and path lengths; architecture and goals
  name the `state` and `path` modules and the `libm` dependency.

### Performance

- On the 100 000-block CAM program (3.7 MB): walking every line's state takes
  about 15 ms, the path lengths of all its moves about 25 ms; 100 000 arcs,
  half with `R` and half with `I J`, about 68 ms (`cargo bench`, x86-64
  desktop, Windows, Rust 1.100).

## [0.2.1] - 2026-12-05

Faster sparse queries and a README with an example for each strength of the
crate. No API changes.

### Performance

- Queries skip runs of lines that cannot match with one scan over their text
  instead of one per line, then jump to the line of the next candidate. On the
  100 000-block program, a literal found in no line takes 0.82 ms instead of
  2.6 ms (about 4.2 GiB/s) and the tool changes 0.36 ms instead of 1.8 ms;
  queries that match on most lines are unchanged (within 1 %).

### Documentation

- The README has an example for each strength of the crate: lossless edits,
  exact decimals, dialects in code and from TOML, line facts, and streaming a
  Windows-1251 file. Every example runs as a doctest.

## [0.2.0] - 2026-12-05

The program store (milestone 2): whole programs with line kinds, edits,
streaming and queries. Minimum supported Rust version: 1.85.

### Added

- `lex::facts` and `lex::LineFacts`: what a line is (`LineKind`: blank, header,
  comment, motion, prep, mcode, other), its block number and its block skip with
  the skip level (`BlockSkip`), in one pass over the tokens and without
  allocation (lexical specification, section 6). The facts agree with nctab
  0.2.1 on the 3 191 lines of the differential test.
- `Dialect::axes`, `Dialect::is_axis` and `Dialect::with_axes`, with the axes of
  the nctab profiles for the built-in dialects; `axes` in dialect files;
  `DialectErrorKind::InvalidAxis`.
- `program::Program`: a whole program in one buffer, lexed once, with its lines
  (`Line`: content, terminator, span, tokens, facts) found by index in O(1) or by
  byte offset in O(log lines), and its tokens read back without allocation
  (program store specification). Memory is exact: the source, 8 bytes per line,
  8 per token and 8 more per word. Sources over 4 GiB are refused with
  `ProgramErrorKind::TooLarge`.
- `Program::replace` and `Program::replace_lines`: edit a program by byte or
  line range; only the lines the edit touches are lexed again, and the returned
  `Change` names the old and new lines (program specification, section 5).
  Refused edits (`OutOfBounds`, `NotCharBoundary`, `TooLarge`) change nothing.
  `Program::shrink_to_fit` gives back the spare capacity edits leave.
- `stream::Reader`: read a program line by line from any `BufRead`, in memory
  bounded by its longest line, with UTF-8, Windows-1251 or Latin-1 decoding, an
  optional line-length limit and errors that name the line (streaming
  specification).
- `text::decode`: decode the bytes of a whole file as nctab does (byte order
  mark, UTF-8, Windows-1251, Latin-1); it agrees with nctab 0.2.1 on 253 byte
  strings, invalid UTF-8 included.
- `query`: find text (`Query::text`, either case or exact, comments skipped
  unless asked), words with value conditions (`Query::word` with `value`, `min`,
  `max`) and G/M codes (`Query::code`, so `G01` finds `G1` and `G1.0`; anything
  else is refused with `QueryErrorKind::BadCode`); walk the tool changes
  (`tool_changes`) and the lines that set a motion mode (`motion_mode_lines`);
  find a block by number (`block`). Each is one lazy pass over the lines,
  without allocation per line or per match, over `Program::lines` or the new
  `Program::lines_in` (query specification). The results agree with nctab
  0.2.1's search and editor navigation on 456 programs.

### Performance

- Lexing with line facts: 21 ms for the 100 000-block program, about
  170 MiB/s; lexing alone is unchanged at about 210 MiB/s.
- Building a `Program` from the 100 000-block program: 22 ms, about 165 MiB/s,
  holding 12.0 MB besides the 3.7 MB source; reading all its tokens back: 3.6 ms,
  about 990 MiB/s; the facts of all its lines: 6.8 ms, about 525 MiB/s.
- Streaming that program through `stream::Reader` with line facts: 22 ms,
  about 165 MiB/s, against 19 ms for the same work on text already in memory.
- Replacing one block of that program: 1.2 µs at the end, 170 µs in the middle,
  350 µs at the start (the rest of the program is moved, not lexed again).
- Queries over the built 100 000-block program: a literal found in half the
  lines 7.4 ms, a literal found in none 2.6 ms (about 1.4 GiB/s), a word with a
  value range 6.5 ms, a G code on every block 5.4 ms, the tool changes 1.8 ms and
  the motion-mode lines 2.3 ms. Lines that cannot match are skipped by a byte
  scan, eight bytes at a time; words are picked out of the token store without
  decoding the other tokens.
- Comparing two `Decimal`s of the same scale no longer widens them to 128 bits.

## [0.1.0] - 2026-12-05

The first release: the lexer (milestone 1). Minimum supported Rust version: 1.85.

### Added

- `number::Decimal`: exact fixed-point decimals with up to 18 digits, compared
  and hashed by value, printed with their written scale.
- `text::lines`: split a program into lines at `\r\n`, `\n` and `\r`, keeping
  each terminator.
- `dialect::Dialect`: the built-in dialects `fanuc-mill`, `fanuc-turn`,
  `haas-mill`, `siemens-iso` and `generic-iso`, and validated custom dialects.
- `lex::tokens`: lossless, allocation-free tokens of a line as the lexical
  specification defines, with the diagnostics `unclosed-comment`, `bad-macro`,
  `word-no-value`, `unexpected-char` and `number-out-of-range`.
- `serde` feature: dialects serialise to and from TOML and other formats, with
  the field names of nctab machine profiles.
- Tests: corpus snapshots, property tests, a differential test against the
  nctab 0.2.1 tokeniser (2 174 lines agree; the only difference is the
  documented digit limit), a fuzz target and a zero-allocation test.

### Performance

- Lexing a 100 000-block CAM program (3.7 MB): 17 ms, about 210 MiB/s, with no
  allocation; line splitting alone about 970 MiB/s (`cargo bench`, x86-64
  desktop, Windows, Rust 1.100).

[Unreleased]: https://github.com/0ndrec/nclex/compare/v0.7.4...HEAD
[0.7.4]: https://github.com/0ndrec/nclex/compare/v0.7.3...v0.7.4
[0.7.3]: https://github.com/0ndrec/nclex/compare/v0.7.2...v0.7.3
[0.7.2]: https://github.com/0ndrec/nclex/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/0ndrec/nclex/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/0ndrec/nclex/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/0ndrec/nclex/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/0ndrec/nclex/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/0ndrec/nclex/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/0ndrec/nclex/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/0ndrec/nclex/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/0ndrec/nclex/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/0ndrec/nclex/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/0ndrec/nclex/releases/tag/v0.1.0
