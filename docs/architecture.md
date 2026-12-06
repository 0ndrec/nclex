# Architecture

This document records how nclex is built and why. It changes with the code: a
pull request that changes a decision here updates this file in the same PR.

## Lessons this design starts from

nclex grew out of performance work on [nctab](https://github.com/0ndrec/nctab),
which processes NC programs in Python. Profiling programs of 200 000 to 1 000 000
lines taught four things that shape everything below:

1. **Algorithms first.** The biggest wins came from not doing work: parsing a line
   only when it is read, testing raw text before tokenising, one pass instead of
   many, and a diff that does not go quadratic on repetitive programs. nclex keeps
   all of these; a faster language does not excuse a slower algorithm.
2. **Objects per token are the cost.** Once the algorithms were right, time went
   into creating one object per word (≈ 1 µs each in Python). nclex therefore never
   allocates per token: tokens are rows in columns over one source buffer.
3. **Crossing a language boundary per line is too expensive.** Bindings must run
   whole-program passes inside Rust and return results or compact arrays, and build
   host-language objects only for the few lines a caller actually looks at.
4. **Exactness is not negotiable.** Programs run on real machines; byte-exact
   round-trip and decimal values that keep their written form are requirements, not
   options.

## Layers

```
nclex
├── dialect     dialect description: data, built-ins, TOML (serde)
├── text        line splitting and terminators
├── number      fixed-point decimal: parse, compare, format
├── lex         tokens of one line, diagnostics
├── program     source buffer + line index + token columns, edits     (M2)
├── stream      line-by-line reading from BufRead, decoding           (M2)
├── query       search, tool changes, motion modes, blocks            (M2)
├── modal       effects of G and M codes                              (M3)
├── state       modal state of every line, snapshots       sim        (M3)
├── path        move lengths and path totals               sim        (M3)
├── lint        Rule trait and rules                       lint, sim  (M4)
├── edit        formatting and transforms                  feature    (M5)
└── diff        normalisation and line diff                feature    (M6)
```

Lower layers never depend on higher ones. `lex` depends only on `dialect`, `text`
and `number`, and has no dependencies outside `core` and `alloc`, so that a `no_std`
build stays possible later without redesign. `state` and `path` sit on `program`
and `modal`; `path` is the only module that uses floating point (`libm`'s
`atan2` and nctab's float steps for arcs), and it rounds every result back to a
decimal.

Bindings live in separate crates in this workspace (`nclex-python` in M7), so the
library's dependency tree stays clean for Rust users.

## Data layout

- **One buffer.** A program owns its source text once, and two columns
  describe it. The line column has 8 bytes per line: its start and where its
  tokens start in the token column. The token column has an 8-byte slot per
  token (start within its line; kind, address, diagnostic and scale packed in
  32 bits) and, for a word, a second slot with its 64-bit value right after it.
  Lengths are not stored: a token ends where the next begins, a line's
  terminator is read from the source. Spaces and comments, a large share of real programs, cost 8 bytes,
  and a word's value is next to it when it is read. A `Line` is a small `Copy`
  handle that borrows the program; tokens are rebuilt from the slots on the fly.
- **Local edits.** An edit lexes the lines it touches and stops where the line
  splitting meets an old line start past the inserted text. Token starts are
  relative to their line, so the slots after the edit move unchanged; only the
  line column after it is shifted.
- **Exact memory.** The heap use of a program is the source + 8 bytes per line +
  8 per token + 8 per word, plus 8; a test checks the figure to the byte.
- **Offsets are `u32`.** One program is limited to 4 GiB of source. Larger input
  is reported as an error at load time rather than silently truncated.
- **Zero-copy text.** Token text is a `&str` slice of the buffer. Nothing is copied
  unless the caller asks for an owned value.
- **Numbers.** `i64` mantissa plus `u8` scale covers every value an NC control
  accepts (≤ 18 significant digits). The written form (sign, leading zeros,
  trailing point) is recovered from the token's source text, so the value type
  stays small. Values outside the range keep their text and get a diagnostic.

## Error model

- Program content never produces `Err`: every input yields tokens and diagnostics.
- A `Diagnostic` has a stable kebab-case `code` (part of the public API), a
  severity, a byte span and a message. Codes are listed in the
  [lexical specification](spec/lexical.md) and never change meaning; new codes may
  be added in minor versions.
- `Result` is reserved for failures outside the program text: an invalid dialect,
  a source larger than 4 GiB, I/O in the streaming reader.

## API principles

Following the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/):

- Types implement `Debug`, `Clone`, `PartialEq`/`Eq`, `Hash` and `Display` where
  meaningful; handles that borrow a program are `Copy`.
- Public enums and structs that may grow are `#[non_exhaustive]`; fields stay
  private behind accessors where an invariant exists.
- Constructors for common cases (`Dialect::fanuc_mill()`), builders for the rest.
- All public types are `Send + Sync`; whole-program passes can run on other threads.
- Names follow the domain: *block* (a line of program), *word* (address + value),
  *address* (the letter), *dialect* (controller description).

## Safety

The crate is `#![forbid(unsafe_code)]`. If a measured hot path ever needs
`unsafe`, the change must come with a benchmark showing the gain, a safety comment
on every block, and a Miri run in CI; this section will list each such place.
