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

1. Move the changelog's *Unreleased* entries under `## [X.Y.Z] - YYYY-MM-DD`.
2. Bump `version` in `Cargo.toml`; update the README if the API example changed.
3. Open a release pull request; merge it when CI is green.
4. Fuzz the merge commit for an hour with the *Fuzz* workflow and wait for it to
   pass:

   ```bash
   gh workflow run fuzz.yml --ref main -f minutes=60
   ```

5. Tag the merge commit and push the tag:

   ```bash
   git switch main && git pull --ff-only
   git tag -a vX.Y.Z -m "nclex X.Y.Z"
   git push origin vX.Y.Z
   ```

6. The *Release* workflow (`.github/workflows/release.yml`) then:
   - checks that the tag matches `Cargo.toml`, that the commit is on `main`, that
     the changelog has an entry for the version and that a *Fuzz* run of at least
     60 minutes passed on the commit, and runs the tests;
   - publishes to crates.io with
     [trusted publishing](https://crates.io/docs/trusted-publishing): a
     30-minute token obtained through OIDC, no API token in repository secrets.
     The job runs in the `release` environment, which only `v*` tags may use;
   - creates the GitHub release from the changelog entry.
7. Check the crates.io page and the docs.rs build.

A failed run publishes nothing. Fix the cause, delete the tag
(`git push origin :refs/tags/vX.Y.Z`), and tag again. Once the publish job has
succeeded the version is permanent: a mistake needs a new patch version, and a
broken version is yanked (`cargo yank --version X.Y.Z`).

## The first release

crates.io allows trusted publishing only for a crate that already exists, so
0.1.0 is published once from a maintainer's machine with an API token. Steps 1–4
of the checklist come first, as for every release, and `publish = false` is
removed from `Cargo.toml` in the release pull request.

1. Sign in to [crates.io](https://crates.io) with GitHub and verify the e-mail
   address in *Account Settings*: crates.io publishes only from accounts with a
   verified address.
2. Create an API token (*Account Settings → API Tokens → New Token*): scope
   **publish-new** only, crate pattern `nclex`, the shortest expiry offered.
3. Publish from the release commit, with the token only in the environment of
   this one shell (`cargo login` would store it on disk):

   ```bash
   git switch main && git pull --ff-only
   cargo publish --dry-run --locked
   CARGO_REGISTRY_TOKEN=<token> cargo publish --locked
   ```

4. Revoke the token on crates.io.
5. On the crate's page: *Settings → Trusted Publishing → Add → GitHub*, with
   repository owner `0ndrec`, repository `nclex`, workflow filename
   `release.yml` and environment `release`.
6. In the same settings, require trusted publishing, so that no API token can
   publish the crate again.
7. Push the tag `v0.1.0` (checklist step 5). The *Release* workflow verifies the
   commit, sees that 0.1.0 is already on crates.io, skips publishing and creates
   the GitHub release. Every later version is published by the workflow.
