# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Diagnostic codes are part of the public API (see [docs/releasing.md](docs/releasing.md)).

## [Unreleased]

### Added

- Project goals, roadmap, architecture, lexical specification, testing and release
  policies.
- Cargo workspace with the `nclex` crate, CI and licences.
- `number::Decimal`: exact fixed-point decimals with up to 18 digits, compared
  and hashed by value, printed with their written scale.
- `text::lines`: split a program into lines at `\r\n`, `\n` and `\r`, keeping
  each terminator.
- `dialect::Dialect`: the built-in dialects `fanuc-mill`, `fanuc-turn`,
  `haas-mill`, `siemens-iso` and `generic-iso`, and validated custom dialects.
- `lex::tokens`: lossless, allocation-free tokens of a line as the lexical
  specification defines, with the diagnostics `unclosed-comment`, `bad-macro`,
  `word-no-value`, `unexpected-char` and `number-out-of-range`.
