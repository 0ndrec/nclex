## What and why

<!-- One logical change. Link the issue it closes, if any. -->

## Test-first checklist

- [ ] A test that fails without this change is in an earlier commit than the code
      (or this PR changes only docs, CI or tooling)
- [ ] Behaviour changes are reflected in the [specification](../docs/spec/lexical.md)
      or other docs, with rule identifiers and test vectors
- [ ] New public items are documented with an example
- [ ] No new `unwrap`, `expect`, panicking index or allocation per token on program input
- [ ] New dependencies are justified below (goal G8)
- [ ] `CHANGELOG.md` has an entry under **Unreleased** for changes users can see

## Notes for reviewers

<!-- Benchmarks if performance changed, trade-offs, open questions. -->
