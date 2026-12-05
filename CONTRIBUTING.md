# Contributing to nclex

Thank you for helping. This document explains how changes get in.

By participating you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
Security vulnerabilities must **not** be reported publicly; see
[SECURITY.md](SECURITY.md).

## Before you start

- Read [goals](docs/goals.md) and [architecture](docs/architecture.md). A change
  that conflicts with a goal needs a discussion in an issue first.
- For anything larger than a small fix, open an issue to agree on the approach.
- Lexing behaviour is defined by the [lexical specification](docs/spec/lexical.md).
  A behaviour change starts as a change to that document.

## Reporting bugs

Include the nclex version, the dialect, a **minimal** input that reproduces the
problem (strip proprietary data), and the expected and actual tokens or
diagnostics.

## Pull requests

Development is test-first; [docs/testing.md](docs/testing.md) describes the cycle
and the kinds of tests.

1. Create a branch from `main` (`fix/unclosed-bracket`, `feat/siemens-dialect`).
2. Commit a failing test first, then the code that makes it pass, then any
   refactoring. Bug fixes start with a regression test.
3. Run the checks CI runs:

   ```bash
   cargo fmt --all --check
   cargo clippy --workspace --all-targets --all-features -- -D warnings
   cargo test --workspace --all-features
   RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
   cargo deny check
   ```

4. Add an entry under **Unreleased** in [CHANGELOG.md](CHANGELOG.md) for changes
   users can see.
5. Open the pull request and fill in the template. One logical change per pull
   request.

### Code guidelines

- No `unsafe` (the crate forbids it), no `unwrap`/`expect`/indexing that can panic
  on program input, no allocation per token.
- Every public item has documentation with an example.
- Diagnostic codes and public names follow [architecture.md](docs/architecture.md);
  an existing code never changes meaning.
- New dependencies need a reason in the pull request (goal G8) and must pass
  `cargo deny`.

### Commit messages

Imperative mood, subject under ~72 characters, conventional prefixes encouraged:

```
test(lex): unclosed parenthesis comment runs to end of line
feat(lex): parenthesis comments
fix(number): reject more than 18 significant digits
```

## Licence

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as in the [README](README.md#license), without any additional terms
or conditions.
