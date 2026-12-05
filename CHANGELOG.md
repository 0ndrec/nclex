# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Diagnostic codes are part of the public API (see [docs/releasing.md](docs/releasing.md)).

## [Unreleased]

### Added

- `lex::facts` and `lex::LineFacts`: what a line is (`LineKind`: blank, header,
  comment, motion, prep, mcode, other), its block number and its block skip with
  the skip level (`BlockSkip`), in one pass over the tokens and without
  allocation (lexical specification, section 6). The facts agree with nctab
  0.2.1 on the 3 191 lines of the differential test.
- `Dialect::axes`, `Dialect::is_axis` and `Dialect::with_axes`, with the axes of
  the nctab profiles for the built-in dialects; `axes` in dialect files;
  `DialectErrorKind::InvalidAxis`.
- `program::Program`: a whole program in one buffer, lexed once, with its lines
  (`Line`: content, terminator, span, tokens, facts) found by index in O(1) or by
  byte offset in O(log lines), and its tokens read back without allocation
  (program store specification). Memory is exact: the source, 8 bytes per line,
  8 per token and 8 more per word. Sources over 4 GiB are refused with
  `ProgramErrorKind::TooLarge`.

### Performance

- Lexing with line facts: 21 ms for the 100 000-block program, about
  170 MiB/s; lexing alone is unchanged at about 210 MiB/s.
- Building a `Program` from the 100 000-block program: 25 ms, about 145 MiB/s,
  holding 12.0 MB besides the 3.7 MB source; reading all its tokens back: 6.6 ms,
  about 540 MiB/s; the facts of all its lines: 9.2 ms, about 390 MiB/s.

## [0.1.0] - 2026-12-05

The first release: the lexer (milestone 1). Minimum supported Rust version: 1.85.

### Added

- `number::Decimal`: exact fixed-point decimals with up to 18 digits, compared
  and hashed by value, printed with their written scale.
- `text::lines`: split a program into lines at `\r\n`, `\n` and `\r`, keeping
  each terminator.
- `dialect::Dialect`: the built-in dialects `fanuc-mill`, `fanuc-turn`,
  `haas-mill`, `siemens-iso` and `generic-iso`, and validated custom dialects.
- `lex::tokens`: lossless, allocation-free tokens of a line as the lexical
  specification defines, with the diagnostics `unclosed-comment`, `bad-macro`,
  `word-no-value`, `unexpected-char` and `number-out-of-range`.
- `serde` feature: dialects serialise to and from TOML and other formats, with
  the field names of nctab machine profiles.
- Tests: corpus snapshots, property tests, a differential test against the
  nctab 0.2.1 tokeniser (2 174 lines agree; the only difference is the
  documented digit limit), a fuzz target and a zero-allocation test.

### Performance

- Lexing a 100 000-block CAM program (3.7 MB): 17 ms, about 210 MiB/s, with no
  allocation; line splitting alone about 970 MiB/s (`cargo bench`, x86-64
  desktop, Windows, Rust 1.100).

[Unreleased]: https://github.com/0ndrec/nclex/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/0ndrec/nclex/releases/tag/v0.1.0
