# nclex

[![crates.io](https://img.shields.io/crates/v/nclex.svg)](https://crates.io/crates/nclex)
[![docs.rs](https://img.shields.io/docsrs/nclex)](https://docs.rs/nclex)
[![CI](https://github.com/0ndrec/nclex/actions/workflows/ci.yml/badge.svg)](https://github.com/0ndrec/nclex/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

**A lossless, dialect-aware lexer and toolkit for CNC programs (ISO 6983 / RS-274
"G-code"), built for tools that must handle programs of millions of lines exactly.**

> **Status: 0.1.** The lexer (milestone 1) is released. The program store and the
> later milestones are in progress, and the API may change between 0.x versions.
> See the [roadmap](docs/roadmap.md).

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

## Installation

```bash
cargo add nclex                    # the lexer
cargo add nclex --features serde   # also load dialects from TOML or JSON
```

## Example

```rust
use nclex::dialect::Dialect;
use nclex::lex::{tokens, TokenKind, Value};
use nclex::text::lines;

let program = "%\r\nO1000\r\nN10 G90 G54 X010.500 (start)\r\nN20 X1 @\r\n%";
let dialect = Dialect::fanuc_mill();

let mut x_values = Vec::new();
let mut problems = Vec::new();
let mut rebuilt = String::new();
for (number, line) in lines(program).enumerate() {
    for token in tokens(line.content(), &dialect) {
        if let TokenKind::Word { address: 'X', value: Value::Number(x) } = token.kind() {
            x_values.push(x.to_string());
        }
        if let Some(problem) = token.diagnostic() {
            problems.push(format!("line {}: {problem}", number + 1));
        }
        rebuilt.push_str(token.text());
    }
    rebuilt.push_str(line.terminator());
}

assert_eq!(x_values, ["10.500", "1"]);
assert_eq!(problems, ["line 4: 7..8: unexpected-char: unexpected character"]);
assert_eq!(rebuilt, program); // byte for byte
```

Whole-program storage with line kinds and queries (`Program`) follows in 0.2.0.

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
| [Program store specification](docs/spec/program.md) | Whole programs: lines, tokens and memory bounds |
| [Streaming and decoding specification](docs/spec/stream.md) | Reading programs line by line from any `BufRead`; decoding files as the reference does |
| [Query specification](docs/spec/query.md) | Search for text, words and codes; tool changes, motion modes, blocks |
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
