# Goals

nclex is a library for programs that read, query and check CNC programs. Each
goal below is a promise with a way to check it; a goal without a check is a
wish, and does not belong here.

Reliability and simplicity come before features: no goal is traded for a
feature, and a feature is planned only if 1.0 needs it
([roadmap](roadmap.md#how-scope-is-decided)).

## G1 — Lossless

Concatenating the text of every token, line by line with each line's terminator,
reproduces the input exactly.

- **Check:** property test over generated programs and the corpus
  (`tokens → text == input`); fuzz target asserting the same on arbitrary input.
- **Applies to:** every input, including malformed programs, mixed line endings
  and a last line without a terminator.

## G2 — Total and panic-free

Every input produces a result. Problems are reported as diagnostics with a stable
code and a byte span; the lexer never returns an error for program content and
never panics.

- **Check:** fuzzing (CI smoke run on every PR; 24 h without findings before each
  minor release from 1.0); `#![forbid(unsafe_code)]` unless a measured need is
  documented in the architecture notes.

## G3 — Exact numbers

Numeric values are fixed-point decimals (integer mantissa and decimal scale) that
keep the written form: leading zeros, sign, trailing point and trailing zeros.
No floating point is used to store or compare program values.

- **Check:** unit and property tests that parse → format round-trips for every
  numeric form in the [lexical specification](spec/lexical.md); values that do not
  fit the fixed-point range are kept as text and reported, never rounded silently.

## G4 — Dialects are data

Everything the lexer needs to know about a controller comes from a `Dialect`
value: comment styles, block-number address, block-skip mark, program delimiters,
axis letters and the code dictionary. Built-in dialects cover at least
`fanuc-mill`, `fanuc-turn`, `haas-mill`, `siemens-iso` and `generic-iso`, with
data cited per code from documents about the controls; user dialects load
from files that are either complete or based on a named revision of a built-in
dialect, and a file that is ambiguous or contradicts itself is refused
([dialect specification](spec/dialect.md)). nctab's machine profiles load
through an adapter.

No G or M code is read by its number in nclex (from 0.4): line kinds, queries,
the modal state and lint take every meaning from the dialect, so a control of
a user's own needs data (a file or a value), never a change to nclex.

- **Check:** a test per built-in dialect against its corpus programs and its
  data file; a round-trip test for the dialect file form; a test per refused
  file case; a test that the codes without a source other than nctab never
  grow in number; a test that renumbers the codes of a dialect and of a
  program together and gets the same line kinds, query results, states and
  diagnostics.

## G5 — Agreement with the reference

On the shared corpus and on generated programs, nclex produces the same tokens,
token kinds, line kinds, block numbers, diagnostic codes, query results and modal
states as the nctab Python reference, except for the differences listed in
[compatibility with nctab](compatibility.md), each of which a specification rule
records.

- **Check:** a differential test job in CI that runs both implementations over the
  corpus and over generated input.

## G6 — Fast and compact

The design targets below are validated, and then enforced, by benchmarks; until a
milestone has measured them they are targets, not claims.

| Measure | Target |
|---|---|
| Lexing throughput, one core, reference corpus | ≥ 200 MB/s |
| Indexed program memory | ≤ source size + 8 B per line + 24 B per token |
| Allocations while lexing | O(1) per program, none per token |
| Benchmark regression gate | > 10 % slower on any tracked benchmark fails CI review |

- **Check:** criterion benchmarks in `benches/`, run on every PR that touches the
  lexer; results recorded in the PR description.

## G7 — A dependable public API

- Every public item is documented, and every public type or function has an
  example that runs as a doctest.
- Semantic versioning, checked with `cargo semver-checks` before every release.
- Enums and structs that may grow are `#[non_exhaustive]`.
- MSRV is declared in `Cargo.toml` and tested in CI.
- **Check:** `missing_docs` is denied; CI builds docs with warnings as errors
  and denies rustdoc's `missing-doc-code-examples` (on nightly).

## G8 — Lean dependencies

The lexer and program store need no runtime dependencies. Optional integrations
(`serde`, parallel passes) sit behind cargo features that are off by default.
The first runtime dependency of the library itself is `libm` (MIT, pure Rust, no
dependencies), only with the `state` feature: it gives path geometry the same
`atan2` on every platform.

- **Check:** `cargo tree -e normal --no-default-features` lists only nclex;
  `cargo deny` checks licences, advisories and duplicate versions.

## Non-goals

These are out of scope for the 0.x and 1.x series. Reopening one needs an issue
that explains the use case.

- **Executing macro programs.** Fanuc Custom Macro B and similar are lexed and
  kept intact, but not evaluated.
- **A machine model.** Canned cycles are not expanded into their moves, work
  offsets and machine coordinates are not tracked, and how a machine moves
  along the path (kinematics, acceleration, cycle time) is not modelled. Path
  geometry is measured in program coordinates.
- **Transforms and diff.** nclex does not shift, scale, rotate, renumber or
  compare programs. Its edits replace exactly the bytes they name
  (`Program::replace`), the lossless primitive such tools are built on.
- **A language server or an editor.** nclex gives positions, spans and
  diagnostics; servers and user interfaces belong to the tools built on it,
  such as nctab.
- **3D-printer firmware dialects** (Marlin, Klipper, RepRap). Nothing prevents a
  dialect description for them later, but they are not designed for or tested.
- **Generating programs from geometry** (CAM) and **talking to controllers** (DNC).
- **Rejecting programs.** nclex reports; deciding what is fatal is the caller's job.
