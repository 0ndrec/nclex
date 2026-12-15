# nclex

[![crates.io](https://img.shields.io/crates/v/nclex.svg)](https://crates.io/crates/nclex)
[![docs.rs](https://img.shields.io/docsrs/nclex)](https://docs.rs/nclex)
[![CI](https://github.com/0ndrec/nclex/actions/workflows/ci.yml/badge.svg)](https://github.com/0ndrec/nclex/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![MSRV](https://img.shields.io/crates/msrv/nclex)](https://github.com/0ndrec/nclex/blob/main/Cargo.toml#L5)

[![CodeQL](https://github.com/0ndrec/nclex/actions/workflows/github-code-scanning/codeql/badge.svg)](https://github.com/0ndrec/nclex/actions/workflows/github-code-scanning/codeql)
[![Fuzz](https://github.com/0ndrec/nclex/actions/workflows/fuzz.yml/badge.svg)](https://github.com/0ndrec/nclex/actions/workflows/fuzz.yml)
[![dependencies](https://deps.rs/repo/github/0ndrec/nclex/status.svg)](https://deps.rs/repo/github/0ndrec/nclex)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success.svg)](https://github.com/0ndrec/nclex/blob/main/src/lib.rs#L57)
[![clippy: pedantic](https://img.shields.io/badge/clippy-pedantic-success.svg)](https://github.com/0ndrec/nclex/blob/main/Cargo.toml#L62-L64)
[![docs: every public item](https://img.shields.io/badge/docs-every%20public%20item-success.svg)](https://github.com/0ndrec/nclex/blob/main/Cargo.toml#L57)

**A lossless, dialect-aware lexer and toolkit for CNC programs (ISO 6983 / RS-274
"G-code"), built for tools that must handle programs of millions of lines exactly.**

> **Status: 0.7, the release candidate.** The lexer (milestone 1), the
> program store with edits, streaming and queries (milestone 2), modal state
> with path lengths (milestone 3, feature `state`), lint with dialect files of
> format 2 (milestone 4, features `lint` and `serde`), dialect data from
> public documents (milestone 5), positions, an incremental state index, a
> program index and statistics for tools built on nclex (milestone 6), and
> the API as 1.0 will freeze it (milestone 7) are released. 1.0 freezes these
> parts and adds no others: see the [roadmap](docs/roadmap.md).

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
cargo add nclex                    # lexer, program store, streaming, queries
cargo add nclex --features serde   # also load dialects from TOML or JSON
cargo add nclex --features state   # also modal state and path lengths
cargo add nclex --features lint    # also lint (with state)
```

## Examples

Each example runs as a test, so it stays true to the released API.

### Every byte is a token, every problem a diagnostic

Lexing never fails: odd input becomes tokens with a stable diagnostic code and a
byte span, and the tokens put back together are the file, byte for byte.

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

### Whole programs: line kinds, queries, edits

A whole program lives in one buffer: lines by index, line kinds, edits that
relex only what changed, and queries that allocate nothing per match.

```rust
use nclex::dialect::Dialect;
use nclex::lex::LineKind;
use nclex::program::Program;
use nclex::query::{Query, tool_changes};

let source = "%\nO1000\nT1 M6\nN10 G0 X0 Y0\nN20 G01 X10. F300\nT2 M6\nN30 G1 Y5. F250\n%\n";
let mut program = Program::new(source, Dialect::fanuc_mill())?;

let line = program.line(4).expect("line 5 exists");
assert_eq!(line.facts().kind(), LineKind::Motion);
assert_eq!(line.facts().block_number(), Some(20));

// `G01` finds G1 and G01; feeds of 300 or more.
let moves: Vec<_> = Query::code("G01")?.find(program.lines()).map(|m| m.text()).collect();
assert_eq!(moves, ["G01", "G1"]);
let fast = Query::word('F').min("300".parse()?).find(program.lines()).count();
assert_eq!(fast, 1);

let tools: Vec<_> = tool_changes(program.lines(), 'T').map(|c| c.tool()).collect();
assert_eq!(tools, [Some(1), Some(2)]);

// Edit one line; only it is lexed again.
let change = program.replace_lines(6..7, "N30 G1 Y5. F350\n")?;
assert_eq!(change.new_lines(), 6..7);
assert_eq!(Query::word('F').min("300".parse()?).find(program.lines()).count(), 2);
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Change one value, keep the rest of the file

An edit replaces exactly the bytes it names. Zero padding, spacing, comments and
`\r\n` endings elsewhere stay as they were, so a diff of the result shows only
the change.

```rust
use nclex::dialect::Dialect;
use nclex::program::Program;
use nclex::query::Query;

let source = "N10 G01 X010.500 Y-2. F300 (ROUGH)\r\nN20 X12.  F300\r\n";
let mut program = Program::new(source, Dialect::fanuc_mill())?;

// Lower every feed of 300 to 250.
let feed = Query::word('F').value("300".parse()?);
while let Some(bytes) = feed.find(program.lines()).next().map(|m| m.source_span()) {
    program.replace(bytes, "F250")?;
}
assert_eq!(program.source(), "N10 G01 X010.500 Y-2. F250 (ROUGH)\r\nN20 X12.  F250\r\n");
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Exact numbers

Values are fixed-point decimals of up to 18 digits. They keep the scale they were
written with and compare by value, with no binary rounding in between.

```rust
use nclex::number::Decimal;

let x: Decimal = "010.500".parse()?;
assert_eq!(x.to_string(), "10.500");
assert_eq!(x, "10.5".parse()?);

// Two values that a `f64` cannot tell apart.
let (a, b): (Decimal, Decimal) = ("1.1".parse()?, "1.09999999999999999".parse()?);
assert!(a > b);
assert_eq!(a.to_f64(), b.to_f64());
# Ok::<(), nclex::number::ParseDecimalError>(())
```

### Dialects are data

Comment syntax, block skip, delimiters, the block-number address and the axes
come from a dialect value, not from code paths per controller. The same line
reads differently on a Fanuc and on a Siemens control in ISO mode, where `( )`
is not a comment:

```rust
use nclex::dialect::Dialect;
use nclex::lex::{facts, tokens, BlockSkip, LineKind, TokenKind};

let line = "/2 N30 G0 X5 (FANUC) ; NOTE";
let comments = |dialect: &Dialect| {
    tokens(line, dialect).filter(|t| t.kind() == TokenKind::Comment).count()
};
assert_eq!(comments(&Dialect::fanuc_mill()), 2);
assert_eq!(comments(&Dialect::siemens_iso()), 1);

// Line facts: a motion block, number 30, skipped at block-skip level 2.
let fanuc = facts(line, &Dialect::fanuc_mill());
assert_eq!(fanuc.kind(), LineKind::Motion);
assert_eq!(fanuc.block_number(), Some(30));
assert_eq!(fanuc.skip().and_then(BlockSkip::level), Some(2));

// A control of your own, in code…
let lathe = Dialect::new("my-lathe")?.with_axes(['X', 'Z', 'C'])?;
assert!(lathe.is_axis('C') && !lathe.is_axis('Y'));
# Ok::<(), Box<dyn std::error::Error>>(())
```

…or, with the `serde` feature, from a file in any serde format, here based on
a built-in dialect and saying only what differs. The
[dialect guide](docs/dialects.md) shows every key and how to check a dialect:

```rust
# #[cfg(feature = "serde")] {
use nclex::dialect::Dialect;
use nclex::modal::Effect;

let dialect: Dialect = toml::from_str(r#"
    format = 2
    name = "my-mill"
    base = "fanuc-mill"
    base_revision = 5
    comment = [";"]
    axes = ["X", "Y", "Z", "A"]

    [add.M]
    "88" = { effects = ["coolant-on"], description = "Through-spindle coolant on" }
"#)?;
assert!(dialect.semicolon_comments() && !dialect.paren_comments());
assert!(dialect.is_axis('A') && !dialect.is_axis('B'));
assert!(dialect.effects('M', 88).contains(Effect::Coolant(true)));
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Files of any size, in any encoding

`stream::Reader` reads line by line from any `BufRead` (a `File` in a
`BufReader`, a socket, a pipe) in memory bounded by the longest line. Old
controls write Windows-1251 or Latin-1; the reader decodes them, and `text::decode`
detects the encoding of a whole file the way nctab does.

```rust
use std::io::BufReader;

use nclex::dialect::Dialect;
use nclex::lex::LineKind;
use nclex::stream::Reader;
use nclex::text::{decode, Encoding};

// "(ЧЕРНОВАЯ)", roughing, in Windows-1251.
let bytes: &[u8] = b"%\r\nO2000 (\xd7\xc5\xd0\xcd\xce\xc2\xc0\xdf)\r\nN10 G0 X0\r\nN20 G1 X5. F200\r\n%\r\n";

let mut reader = Reader::new(BufReader::new(bytes), Dialect::fanuc_mill())
    .with_encoding(Encoding::Cp1251)
    .with_max_line_len(64 * 1024);
let mut moves = 0;
while let Some(line) = reader.next_line() {
    let line = line?; // I/O, bad bytes and overlong lines name the line
    if line.index() == 1 {
        assert_eq!(line.content(), "O2000 (ЧЕРНОВАЯ)");
    }
    moves += usize::from(line.facts().kind() == LineKind::Motion);
}
assert_eq!(moves, 2);

let whole = decode(bytes);
assert_eq!(whole.encoding(), Encoding::Cp1251);
assert!(whole.text().contains("ЧЕРНОВАЯ"));
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Modal state and path lengths

With the `state` feature, nclex walks a program the way the control reads it:
the modes and the position of every axis after each line, then the length of
every move. Lengths are exact decimals rounded half away from zero, the same on
every platform; a move nclex cannot measure says why instead of guessing.

```rust
# #[cfg(feature = "state")] {
use nclex::dialect::Dialect;
use nclex::modal::{Distance, Motion};
use nclex::path::{path_lengths, segments, Measure, Reason};
use nclex::program::Program;
use nclex::state::states;

let source = "G90 G17 G21\nG0 X0 Y0 Z5\nG1 Z0 F200\nG91 X30\n\
              G90 G2 X30 Y20 R10\nG3 X10 Y20 I-10 J0\nG81 X0 Y0 Z-3 R1 F100\nG80 G0 Z50\n";
let program = Program::new(source, Dialect::fanuc_mill())?;

// The state after each line, read in place: nothing is allocated per line.
let mut walk = states(&program);
while let Some(line) = walk.advance() {
    if line.index() == 3 {
        let state = walk.state();
        assert_eq!(state.motion(), Some(Motion::Linear));
        assert_eq!(state.distance(), Distance::Incremental);
        assert_eq!(state.position('X').map(|x| x.to_string()).as_deref(), Some("30"));
    }
}

// Every motion line and what it adds to the path, to 3 decimals.
let measures: Vec<_> = segments(&program, 3).map(|(line, m)| (line.index(), m)).collect();
assert_eq!(measures[0], (1, Measure::Unmeasured(Reason::Position))); // from an unknown start
assert_eq!(measures[3], (4, Measure::Arc("31.416".parse()?)));       // half circle, R10
assert_eq!(measures[5], (6, Measure::Unmeasured(Reason::Cycle)));    // a drilling cycle

let lengths = path_lengths(&program, 3);
assert_eq!(lengths.cutting().to_string(), "97.832");
assert_eq!(lengths.total().to_string(), "150.832");
assert_eq!((lengths.measured(), lengths.unmeasured()), (5, 2));
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Lint

With the `lint` feature, nclex reports what a control would refuse in a
program, or what is probably a mistake. Each code has one category, syntax,
structure or modal, and messages name the dialect's own codes:

```rust
# #[cfg(feature = "lint")] {
use nclex::dialect::Dialect;
use nclex::lint::{Category, Lint, Severity, lint};
use nclex::program::Program;

let source = "%\nO1000\nT1 M6\nG0 X0 Y0 S1000 M3\nG1 X10 F200\nG2 X20 Y0 R4.9\nG91 G0 Z5\nM30\n%\n";
let program = Program::new(source, Dialect::fanuc_mill())?;

let summary = lint(&program);
let found: Vec<_> = summary
    .diagnostics()
    .iter()
    .map(|d| (d.line(), d.severity(), d.code(), d.message()))
    .collect();
assert_eq!(found, [
    (Some(5), Severity::Error, "arc-r-too-small", "chord is longer than 2*R4.9"),
    (Some(8), Severity::Warning, "incremental-not-restored",
     "program ends in G91 (G90 is never restored)"),
]);
assert_eq!((summary.errors(), summary.warnings()), (1, 1));

// Choose what to report by code or by category.
assert!(Lint::new().only_in([Category::Structure]).run(&program).is_clean());
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Scope

nclex covers lexing, program storage, dialects, queries, statistics, modal
state, path lengths and lint for **CNC machine-tool dialects** (Fanuc/ISO,
Haas, Siemens ISO mode and similar); modal state, path lengths and lint sit
behind cargo features. It does not execute, transform or compare programs, and
has no language server: see [goals](docs/goals.md) for what is deliberately
out of scope. Reliability and simplicity come before features.

nclex grew out of [nctab](https://github.com/0ndrec/nctab), a terminal NC editor
and toolkit, which serves as its reference implementation. Python bindings may
follow after 1.0.

## Documentation

| Document | Contents |
|---|---|
| [Goals](docs/goals.md) | What nclex promises, how each promise is measured, non-goals |
| [Roadmap](docs/roadmap.md) | Milestones and their acceptance criteria |
| [Architecture](docs/architecture.md) | Layers, data layout, API principles |
| [Lexical specification](docs/spec/lexical.md) | The normative token grammar the tests are written from |
| [Program store specification](docs/spec/program.md) | Whole programs: lines, tokens and memory bounds |
| [Streaming and decoding specification](docs/spec/stream.md) | Reading programs line by line from any `BufRead`; decoding files as the reference does |
| [Query specification](docs/spec/query.md) | Search for text, words and codes; tool changes, motion modes, blocks, the starts of programs |
| [Statistics specification](docs/spec/stats.md) | Lines by kind and terminator, codes, tools, feeds and speeds, words left out; axis extents, path lengths, units and feed modes (`state`) |
| [Modal state specification](docs/spec/state.md) | Code effects in dialects, the state of every line (`state`), geometry |
| [Lint specification](docs/spec/lint.md) | The rules of `lint` (`lint`), their codes, categories and messages |
| [Dialect specification](docs/spec/dialect.md) | Dialect fields, codes and effects, files of format 2, built-in dialects and their revisions, nctab's profiles |
| [Dialects: a guide](docs/dialects.md) | Making a dialect from a file or in code, every key and effect, checking it on a program |
| [Compatibility with nctab](docs/compatibility.md) | What the differential test compares, and every difference from nctab |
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
