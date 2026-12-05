# Releasing

A version is published only when it meets the whole bar below. Publishing to
crates.io is permanent: a version can be yanked but never replaced or deleted.

## Quality bar for every published version

### Package

- `Cargo.toml` has `description`, `license`, `repository`, `documentation`,
  `readme`, `keywords` (≤ 5), `categories` (valid crates.io slugs),
  `rust-version` and `edition`. `homepage` is set only once a site other than the
  repository exists.
- `publish = false` stays in `Cargo.toml` until the first release is ready, so a
  placeholder can never be published by accident.
- `cargo package --list` contains only sources, licences, README and changelog:
  no corpus, fuzz or CI files (`include` in `Cargo.toml` is an allow-list).
- The package builds from the `.crate` file alone (`cargo publish --dry-run`).

### API and documentation

- `#![deny(missing_docs)]`; every public item is documented and has an example
  that runs as a doctest.
- The crate-level documentation explains what the crate is for, shows a complete
  example, and lists the cargo features.
- docs.rs builds with all features (`[package.metadata.docs.rs]`), and
  feature-gated items show their feature.
- `cargo semver-checks` passes against the previous release; any intended break
  is a minor bump in 0.x (major from 1.0) with a migration note in the changelog.

### Correctness

- CI is green on Linux, Windows and macOS, on stable and on the MSRV.
- `cargo clippy --all-targets --all-features -- -D warnings` is clean.
- `cargo deny check` is clean (licences, advisories, bans, sources).
- Fuzzing has run for at least one hour on the release commit without findings
  (24 hours from 1.0).
- Benchmarks for the release are recorded in the changelog entry when performance
  changed.

## Versioning

- [Semantic Versioning](https://semver.org/). In 0.x, a minor bump may break the
  API; patch releases never do.
- MSRV increases are minor-version changes and are announced in the changelog.
- Diagnostic codes are API: a code never changes meaning; removing one is a
  breaking change.

## Checklist

1. Move the changelog's *Unreleased* entries under the new version and date.
2. Bump `version` in the workspace `Cargo.toml`; update the README if the API
   example changed.
3. Open a release pull request; merge it when CI is green.
4. Tag the merge commit `vX.Y.Z` and push the tag.
5. The release workflow publishes to crates.io with
   [trusted publishing](https://crates.io/docs/trusted-publishing) (no long-lived
   token in repository secrets) and creates the GitHub release from the changelog.
6. Check the crates.io page and the docs.rs build.

Trusted publishing for a crate can be configured on crates.io only after its first
version exists. Version 0.1.0 is therefore published once from a maintainer's
machine with a short-lived, crate-scoped API token, which is revoked right after;
every later release goes through the workflow.
