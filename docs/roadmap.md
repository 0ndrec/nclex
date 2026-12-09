# Roadmap

Each milestone ends in a release that is useful on its own. A milestone is done when
every acceptance criterion is met and checked in CI, not when the code is written.
Goals referred to as G1–G8 are defined in [goals.md](goals.md).

Versions are 0.x until [1.0](#10--api-freeze): minor versions may break the API, and
each break is listed in the changelog with a migration note.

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

## M4 — Lint (`lint` feature) → 0.4.0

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
- [ ] Block rules beyond nctab's, from data the dialects already carry: two
      `G` codes of a line that both take axis words (motion and reference
      return, `G0 G28 X0`), and an arc on a line with neither axis of its plane
- [ ] A number without a decimal point where the control reads it in its
      least input increment (`X10` is 0.010 mm on a Fanuc control unless
      decimal-point programming is on): a warning on the words of the
      addresses a dialect names for it (axes, arc centres, feed), off in a
      dialect that names none; the lexer already keeps whether a point was
      written ([L-5.1](spec/lexical.md))
- [ ] More `M` codes in a block than the dialect allows (one on many
      controls), from dialect data; no limit in a dialect that gives none
- [ ] A zero-radius arc (`I J K` all zero, start and end equal), the one arc
      that N-5 lets through; `R` arcs beyond the arc tolerance and spirals are
      already judged (N-5.1, steps 6 and 8)

Units, which rules need. A program's units stay its own (`G20`/`G21`, already
in the state); a dialect does not fix them, it only says what the control
assumes before them:

- [ ] `default_units` in dialects (`"mm"` or `"inch"`): the units of the lines
      before the first `G20`/`G21`, unknown today
- [ ] Arc tolerance per unit system (`arc_tolerance = { mm = "0.002", inch =
      "0.0001" }`), chosen by the units of the line; in 0.3 it is one value in
      program units, so 0.002 is coarser in an inch program. LinuxCNC, for
      comparison, accepts 0.00005 in or 0.00127 mm for `R` and about 0.028 mm
      (configurable) for the radius difference of `I J K` arcs
- [ ] 0.4.0 published on crates.io by the release workflow

Not in 0.4.0. Nothing of it is stubbed: format 2 refuses keys it does not know
and lint takes any set of rules, so each item comes later without a breaking
change, while a key or a rule that is there but does nothing would make lint
less predictable.

- Sources for the built-in data, and lathe G code systems: to
  [dialect data after 0.4.0](#dialect-data--after-040-in-any-release). All 359
  codes have source `nctab` today; their sources are paid standards or
  manuals that are not public, which should not hold back the release
- Words a code does not accept (an `R` without an arc or a cycle): to the same
  section; it needs a table of the words of each code, with a source
- A work offset (`G54`–`G59`) in a block with a move: to the
  [machine model](#machine-model-sim--after-m4-before-10), with work offsets
- Arcs of several turns (`P` on LinuxCNC) and path totals in units the caller
  chooses: to the machine model, with move geometry
- A tolerance relative to the radius for `I J K` arcs: dropped; N-5.1 judges
  the radius difference with the dialect's tolerance, and a tolerance per unit
  system covers the scale of a program

## Dialect data — after 0.4.0, in any release

New data revisions and new keys of format 2: a program linted under an older
revision keeps its results (D-5.1), so none of this needs a breaking release.

- [ ] Sources for the built-in data: `generic-iso` from GOST 20999-83 and
      NIST RS274NGC (checked against ISO 6983-1:2009 once available), the
      others from their manufacturers' manuals, including the distance codes
      of Fanuc lathes; codes with source `nctab` reach zero before 1.0
      ([research](research/code-dictionaries.md))
- [ ] Lathe G code systems A, B and C as dialect data: in system A, `G90` is
      a turning cycle rather than absolute mode and incremental moves use the
      addresses `U` and `W`; systems B and C keep `G90`/`G91` and differ in
      other codes. A dialect says which system it follows, and `fanuc-turn`
      takes system A in a new revision, which settles the difference that
      revision 1 keeps from 0.3 ([D-5.1](spec/dialect.md))
- [ ] The words each code accepts, with a source, and a lint rule for words a
      code does not accept (an `R` without an arc or a cycle)

## Machine model (`sim`) — after M4, before 1.0

Ideas from LinuxCNC's interpreter (`src/emc/rs274ngc`), whose behaviour is a
useful reference. LinuxCNC is GPL-2.0: nclex takes no code from it, only
behaviour, written again from nclex's own specification and tests.

- [ ] Canned cycles measured: `G73`, `G81`–`G89` expanded into their moves
      (initial and `R` plane, `G98`/`G99` retract, peck depth `Q`) instead of
      *cycle*
- [ ] Work offsets: `G54`–`G59.3`, `G92` and `G53`, so that a move between two
      coordinate systems is measured in machine coordinates; today positions
      are program coordinates; with them, a lint warning for a work offset in
      a block with a move, whose order of application differs between controls
- [ ] Move geometry for viewers: each segment with its start, end, centre,
      plane and turns, not only its length, so that nctab and other tools can
      draw the path from one walk
- [ ] Arcs of several turns: `G2`/`G3` with a turn count (`P` on LinuxCNC)
      add that many full circles. The address is dialect data, off in the
      built-in dialects so that they keep agreeing with nctab; without it a
      helix for thread milling is measured as one turn
- [ ] Path totals in units the caller chooses, so a program that switches
      between `G20` and `G21` adds up correctly; rotary axes stay out of lengths
- [ ] Program index in `query` (no `sim` needed): the line where each program
      number (`O…`, or `:` where the dialect allows it) starts, found in one
      pass, so that a caller finds the target of `M98 P…` or `G65 P…` without
      scanning the program; calls are found, not executed (executing macro
      programs stays a non-goal, [goals](goals.md))

## M5 — Edit (`edit` feature) → 0.5.0

- [ ] Number formatting with rounding modes and "preserve original" style
- [ ] Transforms: shift, scale, mirror, rotate, renumber, strip block numbers,
      case, feed scaling, address arithmetic, find/replace
- [ ] Output as changed lines only, so untouched bytes are never rewritten (G1)

## M6 — Diff (`diff` feature) → 0.6.0

- [ ] NC-aware normalisation (block numbers, whitespace, comments, case, numeric value)
- [ ] Line diff that stays near-linear on repetitive programs

## M7 — Python bindings → 0.7.0

- [ ] `nclex` on PyPI (PyO3 + maturin, abi3 wheels for Linux, Windows, macOS on
      x86_64 and arm64)
- [ ] nctab uses nclex when a wheel exists and keeps its Python reference otherwise

## 1.0 — API freeze

- [ ] nctab has run on nclex for a full release cycle without API changes
- [ ] 24 h fuzzing without findings; `cargo semver-checks` clean
- [ ] Every public item has a runnable example

## Toolchain after 1.0 — Rust 1.100 and nalgebra

The 0.x series keeps MSRV 1.85. Modal-state geometry (`sim`: positions, arc
centres, lengths) stays on its own exact integer arithmetic plus `libm`
([geometry libraries](research/geometry-libraries.md)) in every series. The
stable 1.x series moves to a newer toolchain and uses a maintained
linear-algebra crate for the coordinate transforms of M5 only:

- [ ] MSRV raised to Rust 1.100 (stable since 2026-11-09), announced in the
      changelog of the release that raises it
- [ ] Rotate, mirror and scale (`edit`) built on
      [nalgebra](https://crates.io/crates/nalgebra) (0.35 needs Rust 1.89);
      nothing else depends on it
- [ ] nalgebra stays an implementation detail: no nalgebra type in the public API,
      so its 0.x releases cannot break nclex 1.x
- [ ] Results stay identical on every platform: nalgebra with its `libm-force`
      feature, checked by the same tests on Linux, Windows and macOS
- [ ] Licence policy reviewed: nalgebra and simba are Apache-2.0 only, while
      `deny.toml` asks for dependencies usable under both MIT and Apache-2.0
- [ ] No regression: the differential test against nctab and the benchmarks give
      the same results for rotate, mirror and scale as before the move

## 2.0 and later — cycle time

Out of scope for 0.x and 1.x (see the non-goals in [goals](goals.md)): a large
task of its own, which would need machine data that dialects do not carry and
an API of its own.

- [ ] Cycle time: feed and rapid limits, acceleration per axis and a
      look-ahead over trapezoid profiles, as machine data; a time per line that
      sums to the program's, clearly an estimate (overrides and dwell waits
      left out)
