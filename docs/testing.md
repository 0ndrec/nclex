# Testing

nclex is developed test-first. A behaviour exists when a test demands it; code
that no test requires is removed.

## The cycle

1. **Specify.** If the change affects lexing or any other documented behaviour,
   update the relevant document first ([lexical specification](spec/lexical.md),
   [goals](goals.md)). New behaviour gets a rule identifier and test vectors.
2. **Red.** Write the test and run it. It must fail, and fail for the expected
   reason (an assertion, not a compile error in unrelated code). Commit it.
3. **Green.** Write the least code that makes it pass. Commit.
4. **Refactor.** Improve the code with all tests green. Commit.

A pull request shows this history: the failing test lands in a commit before the
code that satisfies it. Reviewers check out that commit to see it fail. Squashing
on merge is fine; the history is for review.

Bug fixes follow the same cycle: the first commit is a regression test that
reproduces the bug.

## Kinds of tests

| Kind | Where | What it proves |
|---|---|---|
| Unit | `#[cfg(test)] mod tests` next to the code | Internal pieces behave as intended |
| Specification | `tests/spec_*.rs` | Each `L-…` rule and `V…` vector of the specification, one test per rule, named after it (`l_4_3_unclosed_comment`) |
| Doc | `///` examples on every public item, required by rustdoc's `missing-doc-code-examples` lint in the docs job; the README and the [dialect guide](dialects.md), whose Rust examples run as doctests and whose dialect files `tests/guide_dialects.rs` loads | The documented API works as shown |
| Property | `tests/prop_*.rs` (proptest) | Invariants over generated input: losslessness (G1), totality (G2), value round-trip (G3) |
| Snapshot | `tests/corpus.rs` + `tests/snapshots/*.tokens` | Token dumps of every corpus program stay as reviewed |
| Differential | `tests/differential/` + CI job | Same tokens, diagnostics, line facts, decodings, query results, modal states, path lengths and lint diagnostics (with their serialised fields) as the nctab reference (G5); differences in [compatibility](compatibility.md) |
| Fuzz | `fuzz/` (cargo-fuzz) | `lex`: no panics and losslessness on arbitrary bytes; `program`: any sequence of edits leaves the program a fresh build would give; `path`: the state walk and path geometry never panic, every way to a line's state agrees, and the sums are those of the measures; `lint`: lint never panics, its diagnostics are sorted and counted as specified, and choosing codes reports exactly those |
| Cost | `tests/lint_cost.rs` + CI job, release build | Lint takes at most 2.5 times the walk on generated programs (one without delimiter, end or tool, so that no rule is done early), and each built-in rule alone stays within its budget (N-2.7) |
| Benchmark | `benches/` (criterion) | Throughput and memory targets (G6); not pass/fail in CI, reported in PRs |

## Corpus

`corpus/` holds real-world-shaped NC programs, each with a short note on where its
shape comes from. Programs from nctab's test suite are imported first. Proprietary
programs are never committed; reduce a failing program to a minimal reproduction.

Corpus files are kept byte-exact: `.gitattributes` disables line-ending conversion
for them.

## Running

```bash
cargo test --all-features          # unit, specification, doc, property, snapshot
NCLEX_BLESS=1 cargo test --test corpus   # accept new or changed snapshots, then review the diff
cargo +nightly fuzz run lex fuzz/corpus/lex corpus -- -max_total_time=60 -dict=fuzz/nc.dict
cargo +nightly fuzz run program fuzz/corpus/program corpus -- -max_total_time=60 -dict=fuzz/nc.dict
cargo +nightly fuzz run path fuzz/corpus/path corpus -- -max_total_time=60 -dict=fuzz/nc.dict
cargo +nightly fuzz run lint fuzz/corpus/lint corpus -- -max_total_time=60 -dict=fuzz/nc.dict
uv run --no-project --with nctab==0.2.1 python tests/differential/generate.py   # refresh the reference
cargo bench
cargo test --release --features lint --test lint_cost -- --test-threads=1 --nocapture   # lint cost (N-2.7)
```

CI fuzzes every change for 60 seconds per target. Longer runs use the *Fuzz* workflow, started
by hand; a release needs a passing run of at least 60 minutes on its commit
([releasing](releasing.md)):

```bash
gh workflow run fuzz.yml --ref main -f minutes=60
```

## Rules

- Tests are deterministic: property tests use a fixed seed in CI
  (`PROPTEST_RNG_SEED`) and print the failing case; no test depends on time, locale or the file system outside
  `corpus/`.
- A snapshot change is reviewed like code; never accept snapshots blindly.
- Coverage is measured (`cargo llvm-cov`) and reported in CI. It is a guide, not a
  gate: a missing test for a specification rule is a review finding regardless of
  the percentage.
