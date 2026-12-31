# Roadmap

Each milestone ends in a release that is useful on its own. A milestone is done when
every acceptance criterion is met and checked in CI, not when the code is written.
Goals referred to as G1–G8 are defined in [goals.md](goals.md).

Versions are 0.x until [1.0](#10--api-freeze): minor versions may break the API, and
each break is listed in the changelog with a migration note.

## How scope is decided

Reliability and simplicity come before features. An item is on this roadmap
only if 1.0 needs it; when in doubt, it is left out. Nothing is stubbed: a key,
a rule or a type exists only once it does what it says. What 1.0 does not need
is either a [possibility after 1.0](#future-possibilities--after-10) or a
[non-goal](goals.md#non-goals).

nclex 1.0 is seven parts, and nothing more:

| Part | Modules | Feature |
|---|---|---|
| Lossless lexer | `text`, `number`, `lex`, `stream` | |
| Program store | `program` | |
| Dialect system | `dialect`, `modal` | `serde` for files |
| Queries | `query` | |
| Modal state | `state` | `state` (`sim` before 0.7) |
| Basic geometry | `path`: positions, arc centres, lengths | `state` (`sim` before 0.7) |
| Basic diagnostics | the lexer's diagnostics, `lint` | `lint` |

## M0 — Foundations

Repository, policies and tooling, so that every later change lands test-first and
release-ready.

- [x] Goals, roadmap, architecture, lexical specification, testing and release docs
- [x] Cargo workspace with the `nclex` crate: complete crates.io metadata, lints,
      MSRV 1.85, edition 2024
- [x] CI: format, clippy (warnings denied), tests on Linux/Windows/macOS, MSRV build,
      docs with warnings denied, `cargo deny`, `cargo package` dry run
- [x] Dual MIT / Apache-2.0 licence, contributing guide, security policy,
      code of conduct, changelog

**Release:** none. The crate name is not reserved with a placeholder (crates.io
asks authors not to squat names); 0.1.0 is the first publication.

## M1 — Lexer → 0.1.0

The smallest library worth publishing: lossless, dialect-aware tokens for one line
or a whole text.

- [x] `Dialect` value with the five built-in dialects (G4) and TOML loading behind
      the `serde` feature
- [x] Line splitting that preserves `\r\n`, `\n`, `\r` and a missing final terminator
- [x] Tokens with kinds, byte spans and exact numeric values for every rule in the
      [lexical specification](spec/lexical.md)
- [x] Diagnostics `unclosed-comment`, `bad-macro`, `word-no-value`, `unexpected-char`
- [x] Fixed-point decimal type: parse, compare, format in the written form (G3)
- [x] Shared corpus imported from nctab, with expected token dumps (snapshot tests)
- [x] Differential test against the nctab reference tokeniser (G5)
- [x] Fuzz target for losslessness and panics (G1, G2)
- [x] Criterion benchmark; throughput and memory measured and recorded (G6)
- [x] Release workflow with trusted publishing, and an hour-long fuzzing run that
      gates every release ([releasing](releasing.md))
- [x] 0.1.0 published on crates.io; trusted publishing configured for later versions

## M2 — Program store → 0.2.0

Whole programs in one buffer, queried without per-line objects.

- [x] `Program`: source buffer + line index + columnar token storage
- [x] Line classification: kind (header, motion, prep, M-code, other, blank,
      comment), block number, block-skip level
- [x] Edits by line range (for editors) that relex only the changed lines
- [x] Streaming reader over `BufRead` for constant-memory passes
- [x] Queries: literal and address/value search, tool changes, motion-mode changes,
      block-number lookup
- [x] 0.2.0 published on crates.io by the release workflow (trusted publishing)

## M3 — Modal state (`sim` feature) → 0.3.0

- [x] Modal groups from dialect data (motion, plane, distance mode, compensation,
      canned cycles, units, spindle, coolant)
- [x] State machine with snapshots every N lines; state at any line in O(N)
- [x] Positions, arc centres from IJK or R, arc and path lengths with exact,
      documented rounding
- [x] States and path lengths checked line by line against nctab; differences
      recorded in [compatibility](compatibility.md)
- [x] Fuzz target for the state walk and path geometry
- [x] 0.3.0 published on crates.io by the release workflow

## M4 — Lint and dialect files (`lint` feature) → 0.4.0

Steps in order, each a pull request that lands its tests before its code:

- [x] [Lint specification](spec/lint.md): diagnostics, the walk, the fourteen
      rules nctab ships (21 codes) and every difference from them
- [x] [Dialect specification](spec/dialect.md): nclex's own file form
      (`format = 2`), explicit and refusing every ambiguous or contradictory
      file, built-in dialects defined by data files with a source per code
      and a revision; files of 0.3 keep loading
      ([research](research/dialect-files.md))
- [x] Dialects as specified: one code table with effects and descriptions,
      complete tables, tool change, radius tolerance, the consistency rules
      for builders (D-1, D-2); format 2, the form of 0.3 (deprecated) and
      every refused case (D-3, D-4); the data files, sources, revisions and
      their CI check, revision 1 as 0.3 plus nctab's dictionaries (D-5); the
      nctab adapter, with the differential test moved onto it (D-6); the
      `convert_dialect` example (D-8)
- [x] `Rule` trait; rules see the program once, in order, and may stop early;
      order, selection and summary (N-2); the rules of lines and blocks (N-3)
- [x] The modal rules (N-4)
- [x] The arc rules (N-5), with exact radii
- [x] Diagnostics serialisable with `serde` (N-2.6); the differential test
      against nctab's check on the corpus and generated programs; a fuzz
      target; a benchmark that holds lint to 2.5 times the walk (N-2.7)
- [x] Two G codes of one modal group in a block (N-7.1)
- [x] A feed motion and a reference return taking the same axis words
      (`G1 G28 Z0`, N-7.2); an arc on a line without an axis of its plane
      needs no rule of its own

0.4.0 publishes lint and dialect files of format 2 for the first time. Their
contracts are settled before it, so that later releases only add to them:

- [x] Three lint categories, and no others. Every code has one, from what its
      rule needs to judge a line:
  - **syntax**: how a word is written, from the lexer alone:
    `unclosed-comment`, `word-no-value`, `bad-macro`, `unexpected-char`,
    `number-out-of-range`;
  - **structure**: one block, or the frame of the program, with the dialect's
    data and no modal state: `duplicate-address`, `unknown-code`,
    `length-comp-without-offset`, `missing-program-end`, `missing-delimiter`,
    `modal-group-conflict`, `axis-words-conflict`;
  - **modal**: the modal state across lines, positions and arcs included:
    `comp-without-offset`, `cutting-without-spindle`, `speed-without-spindle`,
    `incremental-not-restored`, `feed-missing`, `tool-not-changed`,
    `cycle-without-cancel` and the five arc codes.

  A rule has one category, which every code it reports has; a rule of a
  caller's own gives its own. A caller chooses the codes to report by
  category as well as by code (N-2.4, N-2.8). A check that fits none of the
  three is not a rule of nclex
- [x] One `Severity` for the diagnostics of the lexer and of lint, with `Info`
- [x] Meaning from the dialect only. Effects for the tool change, the program
      end and tool length compensation join those of M-1.1; lint's rules, line
      kinds and the motion-mode query read effects and never a G or M code by
      its number, and messages name the dialect's own codes. The tool change
      is no longer named after `M6`. A test renumbers the codes of a dialect
      and of a program together and requires the same states, diagnostics and
      query results (G4), so a control of a user's own needs data, never a
      change to nclex
- [x] Initial modes in dialects: the units (`default_units`, `"mm"` or
      `"inch"`) and the plane of the lines before the first code that sets
      them; before, the units were unknown there and the plane was that of
      `G17`, read by its number, also on a lathe
- [x] Arc and radius tolerances per unit system (`arc_tolerance_mm`,
      `arc_tolerance_inch`, `radius_tolerance_mm`, `radius_tolerance_inch`),
      chosen by the units of the line: 0.002 and 0.001 in millimetres, 0.0002
      and 0.0001 in inches; in 0.3 the arc tolerance was one value in program
      units, so 0.002 was coarser in an inch program. LinuxCNC, for
      comparison, accepts 0.00005 in or 0.00127 mm for `R` and about 0.028 mm
      (configurable) for the radius difference of `I J K` arcs
- [x] 0.4.0 published on crates.io by the release workflow

## M5 — Dialect data → 0.5.0

Built-in data that the controls agree with, and dialects of a user's own that
need nothing from nclex but data. Every change to built-in data in this
milestone lands in one new revision of each built-in dialect, so a file based
on one of them has to follow at most once.

- [x] A code with no document behind it has no `source` in the data files,
      instead of the identifier `nctab` on 359 codes, and the test counts
      those codes (D-5.2); a revision rises once a release and only when the
      dialect changes, not its sources or layout, and CI compares the data
      files with the last release (D-5.3)
- [x] `generic-iso` sourced from public documents, GOST 20999-83 and NIST
      RS274NGC ([research](research/code-dictionaries.md)); in the other
      dialects the codes without a source only go down in number (D-5.2),
      and do not hold back a release
- [x] Syntax: a number without a decimal point where the control reads it in
      its least input increment (`X10` is 0.010 mm on a Fanuc control unless
      decimal-point programming is on), on the addresses a dialect names for
      it, off in a dialect that names none; the lexer already keeps whether a
      point was written ([L-5.1](spec/lexical.md)): a warning
      `number-without-point` ([N-7.5](spec/lint.md)) on the addresses of a
      dialect's `implied_point` ([D-1.6](spec/dialect.md)), which no
      built-in dialect names, as no source gives their controls'
- [x] Structure: more `M` codes in a block than the dialect allows, with no
      limit in a dialect that gives none: an error `too-many-m-codes`
      ([N-7.4](spec/lint.md)); `generic-iso` allows four, as NIST RS274NGC
      does, and the other built-in dialects give no limit until a source
      gives theirs ([D-1.5](spec/dialect.md))
- [x] Modal: a zero-radius arc (`I J K` all zero, start and end equal), the
      one arc that N-5 lets through: a warning `arc-zero-radius`
      ([N-7.3](spec/lint.md))
- [x] 0.5.0 published on crates.io by the release workflow

## M6 — Foundations for tools → 0.6.0

What editors, checkers and viewers built on nclex need around the program
store, with no server or user interface of nclex's own.

- [x] Source helpers: a byte offset to its line and column and back, with
      columns in characters and in UTF-16 code units, as editors count them;
      tokens and query matches with spans in the program's own coordinates;
      the token at an offset
- [x] Incremental state: a state index notices a program it was not built
      for, or one changed without `update`; after an edit it keeps the
      snapshots past the line where the new state equals the old one; a walk
      starts from the nearest snapshot
- [x] Program index in `query`: the line where each program number (`O…`)
      starts, found in one pass, so that a caller finds the target of
      `M98 P…` or `G65 P…` without scanning the program; calls are found, not
      executed. `:` is left out: no dialect makes it an address
- [x] Statistics in one pass, as plain values: lines by kind and by
      terminator, the codes used, the tools, the range of feeds and speeds,
      and the words these leave out (expressions); with the modal state, the
      extent of each axis (at the ends of lines), the path totals, and the
      motion lines in each of the units and feed modes
- [x] 0.6.0 published on crates.io by the release workflow

## M7 — Release candidate → 0.7.0

The API as 1.0 will freeze it, and what real programs showed missing:

- [x] Axis words that are not a move: a dwell, offsets, a macro call, a
      coordinate system setting (`no-move`, `call`, `set-position`)
- [x] Fanuc lathes in the G code system A: incremental addresses (`U` and
      `W` for `X` and `Z`) as dialect data, feed per revolution at the start,
      `G90`, `G92` and `G94` as turning cycles
- [x] Word roles without an address, for a control without such a word: a
      Fanuc lathe's `T` word gives the offset number, and its `H` moves `C`
- [x] What the machine decides, as dialect data: the tool offset digits of
      the `T` word (`T0303`), the speed group (`G96`, `G97`, `G50 S`); and no
      path length for a move of a rotary or other axis beside `X Y Z`
- [x] Feature `sim` renamed `state`: it gives the modal state and path
      lengths, not a simulation
- [x] Dialect files without `format` (the form of 0.3, deprecated in 0.4) are
      no longer read as dialects; nctab's profiles keep loading through
      `dialect::nctab`
- [x] Every public enum and struct that may grow is `#[non_exhaustive]`;
      `cargo semver-checks` runs in CI
- [x] README, specifications and examples describe 0.7 and nothing else
- [x] 0.7.0 published on crates.io by the release workflow

## 0.7.1 — Axis clamps

A patch release before 1.0: it adds to the API and breaks nothing, so the
four weeks without a breaking change still count from 0.7.0.

- [x] The axis clamp group, `axis-clamp` and `axis-unclamp`, with the axes
      each code acts on (`clamp_axes`), for the brakes a program engages and
      releases itself ([D-1.3, D-1.4, D-2.4](spec/dialect.md))
- [x] The clamp of each axis in the state, unknown at the start and after a
      call (`State::clamped`, [M-2.9](spec/state.md))
- [x] `clamped-axis-moves` ([N-7.6](spec/lint.md)), a warning for a motion
      line that moves a clamped axis, under a dialect with clamp codes only;
      no built-in dialect has them
- [ ] 0.7.1 published on crates.io by the release workflow

## 0.7.2 — Tool loads

A patch release before 1.0: it adds a query and breaks nothing, so the four
weeks without a breaking change still count from 0.7.0.

- [x] `tool_loads` ([S-3.5](spec/query.md)): the lines where a tool is loaded,
      by a code of `tool-change` where the dialect has one and by the tool
      word where it has none, each with the state's tool; a tool word that
      only selects the next tool loads nothing. The first item of
      [#82](https://github.com/0ndrec/nclex/issues/82)
- [x] 0.7.2 published on crates.io by the release workflow

## 0.7.3 — Feeds, speeds and variable names

A patch release before 1.0: it corrects values that were wrong, reads macro
variables with a name, and breaks nothing in the API, so the four weeks without
a breaking change still count from 0.7.0.

- [x] A feed, speed or speed limit given by an expression (`F#1`) is unknown,
      not the one before it ([M-2.5](spec/state.md)), and `feed-missing` is
      not reported after one ([N-4.6](spec/lint.md)). The first item of
      [#85](https://github.com/0ndrec/nclex/issues/85)
- [x] Macro variables with a name: `[#_ALM]=100` in every dialect, and
      `#_OFSX` for the names a dialect gives ([L-4.6](spec/lexical.md),
      [D-1.9](spec/dialect.md)).
      [#86](https://github.com/0ndrec/nclex/issues/86)
- [x] `WH [ … ] DO1`, Haas's short form of `WHILE` ([L-4.7](spec/lexical.md))
- [x] 0.7.3 published on crates.io by the release workflow

## 0.7.4 — Axis words that are not a move

A patch release before 1.0: it corrects positions that were wrong and breaks
nothing in the API, so the four weeks without a breaking change still count
from 0.7.0. The items of [#92](https://github.com/0ndrec/nclex/issues/92).

- [x] Codes with a fraction (`G50.1`) have effects like any other
      ([D-1.3](spec/dialect.md))
- [x] The axis words beside a `G` code the dialect does not know
      ([M-2.6](spec/state.md))
- [x] `G68`, `G51` in `fanuc-mill` and `haas-mill`, `G54.1` and `G66` in
      `fanuc-mill`, `G31`, `G47` and `G110` to `G129` in `haas-mill`
      ([D-5.1](spec/dialect.md))
- [ ] 0.7.4 published on crates.io by the release workflow

## 1.0 — API freeze

- [ ] No breaking change for at least four weeks after 0.7.0
- [ ] 24 h fuzzing without findings; `cargo semver-checks` clean
- [ ] Every public item has a runnable example
- [ ] The differential test against nctab passes, with every difference
      listed in [compatibility](compatibility.md)

## Future possibilities — after 1.0

Not needed for 1.0, and none may break the 1.x API. Each starts with an issue
that shows its use, and is weighed by the same rule: reliability and
simplicity before features.

- Python bindings: a separate crate, `nclex-python`, on PyPI (PyO3 and
  maturin, abi3 wheels for Linux, Windows and macOS on x86_64 and arm64);
  nctab runs on nclex where a wheel exists and keeps its Python reference
  otherwise
- Incremental lint: the diagnostics of an edited program from the changed
  lines on, with the state index
- Move geometry for viewers: each segment's start, end, centre and plane,
  not only its length
- Arcs of several turns (`P` on LinuxCNC), and path totals across a change of
  units (`G20`/`G21`); today lengths are added as written, whatever the units
  of their lines
- The words each code accepts, with a source, and a structure rule for words
  a code does not accept (an `R` without an arc or a cycle)
- Vendor dialects sourced from the manufacturers' manuals, as new data
  revisions
- Lint's syntax and structure rules without the modal state, in builds
  without the `state` feature
- A dialect file based on a dialect of the caller's own, not only on a
  built-in one, so that a shop derives each machine from a dialect of its
  own. Taken out of M5 on 2026-12-11: it needs a second way to read files
  beside reading a `Dialect`, read in two steps, for a need that a dialect
  built in code or a complete file per machine already meets. A first
  version is the branch `feat/dialect-file-any-base`
  ([#56](https://github.com/0ndrec/nclex/pull/56), closed)
- Lathes: a built-in `haas-turn` from Haas's lathe operator's manual, and
  `X` as a diameter in arcs and path lengths once a source gives the rule
  for `I` and `K` on a diameter axis. Incremental addresses and the G code
  system A of `fanuc-turn` came in 0.7, from FANUC's documents for the
  Series 0i-F
- Annotations a CAM system adds at the start of a line, such as a
  post-processor's trace tags `[L0067, B000020]`, as dialect data that lexes
  them apart from the block
  ([#52](https://github.com/0ndrec/nclex/issues/52), option B), once a
  second CAM system's trace format shows the form generalises. Until then
  the caller removes them before lexing, as the dialect guide shows

## Removed

Removed on 2026-12-10, when the roadmap was narrowed to what 1.0 needs. They
are [non-goals](goals.md#non-goals) for 0.x and 1.x:

- **Machine model:** canned cycles expanded into their moves, work offsets
  (`G54`–`G59.3`, `G92`, `G53`) and machine coordinates, and with them a lint
  warning for a work offset in a block with a move
- **Edit** (formerly M5): number formatting and transforms (shift, scale,
  mirror, rotate, renumber, find and replace). `Program::replace` and
  `replace_lines` are the lossless primitives that callers build them on
- **Diff** (formerly M6): NC-aware normalisation and line diff
- **Toolchain after 1.0:** MSRV 1.100 and nalgebra, which only the transforms
  needed
- **Cycle time** (formerly 2.0 and later): machine data, acceleration and
  look-ahead are machine kinematics
