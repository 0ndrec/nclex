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
- [ ] 0.3.0 published on crates.io by the release workflow

## M4 — Lint (`lint` feature) → 0.4.0

- [ ] `Rule` trait; rules see the program once, in order, and may stop early
- [ ] The fourteen rules nctab ships, with the same codes and messages
- [ ] Diagnostics serialisable with `serde`

Units, which rules and path lengths both need. A program's units stay its own
(`G20`/`G21`, already in the state); a dialect does not fix them, it only says
what the control assumes before them:

- [ ] `default_units` in dialects (`"mm"` or `"inch"`): the units of the lines
      before the first `G20`/`G21`, unknown today
- [ ] Arc tolerance per unit system (`arc_tolerance = { mm = "0.002", inch =
      "0.0001" }`), chosen by the units of the line; in 0.3 it is one value in
      program units, so 0.002 is coarser in an inch program
- [ ] Path totals in units the caller chooses, so a program that switches
      between `G20` and `G21` adds up correctly; rotary axes stay out of lengths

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
