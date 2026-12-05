# nclex

[![CI](https://github.com/0ndrec/nclex/actions/workflows/ci.yml/badge.svg)](https://github.com/0ndrec/nclex/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

**A lossless, dialect-aware lexer and toolkit for CNC programs (ISO 6983 / RS-274
"G-code"), built for tools that must handle programs of millions of lines exactly.**

> **Status: pre-release.** Milestone 0 (foundations) is in progress; nothing is
> published on crates.io yet. The API shown below is the design target and will
> change. See the [roadmap](docs/roadmap.md).

## Why

CAM systems emit NC programs with hundreds of thousands to millions of blocks.
Editors, checkers, post-processors and DNC tools all need to read them, and most
either parse loosely (and lose formatting) or parse slowly. nclex aims to be the
shared foundation:

- **Lossless.** Every byte of the input belongs to exactly one token. Writing the
  tokens back reproduces the file byte for byte, so tools can change one word
  without disturbing spacing, case, comments or line endings.
- **Exact numbers.** Values are fixed-point decimals that remember how they were
  written: `X010.500` stays `X010.500` unless you change it. No floating point in
  the core.
- **Dialects are data.** Comment syntax, address letters, block-skip and program
  delimiters come from a dialect description (built-in or loaded from TOML), not
  from code paths per controller.
- **Never fails.** Any input produces tokens plus diagnostics with stable codes and
  byte spans. The lexer does not panic and does not reject programs.
- **Fast by design.** Zero-copy tokens over one source buffer, compact columnar
  storage, whole-program passes with no per-token allocation.

## Planned API (draft)

```rust,ignore
use nclex::{Dialect, Program, TokenKind};

let dialect = Dialect::fanuc_mill();
let program = Program::parse("%\nO1000\nN10 G90 G54 X10.5 (start)\n%\n", &dialect);

for line in program.lines() {
    for token in line.tokens() {
        if let TokenKind::Word { address, value } = token.kind() {
            println!("{address}{value} at {:?}", token.span());
        }
    }
}
assert_eq!(program.to_string(), "%\nO1000\nN10 G90 G54 X10.5 (start)\n%\n");
```

## Scope

nclex covers lexing, program storage, modal state, analysis (lint), transforms and
diff for **CNC machine-tool dialects** (Fanuc/ISO, Haas, Siemens ISO mode and
similar), each layer behind a cargo feature. See [goals](docs/goals.md) for what
is deliberately out of scope.

Python bindings (`pip install nclex`) are planned; the first consumer is
[nctab](https://github.com/0ndrec/nctab), a terminal NC editor and toolkit.

## Documentation

| Document | Contents |
|---|---|
| [Goals](docs/goals.md) | What nclex promises, how each promise is measured, non-goals |
| [Roadmap](docs/roadmap.md) | Milestones and their acceptance criteria |
| [Architecture](docs/architecture.md) | Layers, data layout, API principles |
| [Lexical specification](docs/spec/lexical.md) | The normative token grammar the tests are written from |
| [Testing](docs/testing.md) | Test-driven workflow and the kinds of tests we keep |
| [Releasing](docs/releasing.md) | The crates.io quality bar and release checklist |

## Minimum supported Rust version

Rust **1.85** (edition 2024). Raising the MSRV is a minor-version change and is
noted in the [changelog](CHANGELOG.md).

## Contributing

Contributions are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md); nclex
is developed test-first, and every behaviour change starts with a failing test.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
