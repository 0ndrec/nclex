# Compatibility with nctab

nclex is a product of its own: its behaviour is defined by its
[specifications](#specifications), not by another program. It started from
[nctab](https://github.com/0ndrec/nctab), a terminal NC editor and toolkit, and
uses nctab as a **reference implementation**: a differential test runs both on
the same programs and requires the same results, so that nctab can move onto
nclex (through Python bindings, after 1.0) without changing what its users see.

This page is the single list of every place where the two differ. A difference
is never silent: it is either listed here or a bug.

**Reference version:** nctab **0.2.1**, pinned in
[`ci.yml`](../.github/workflows/ci.yml) and in
[`generate.py`](../tests/differential/generate.py).

## What is compared

| Area | nclex | nctab | Reference data | Inputs |
|---|---|---|---|---|
| Lines, tokens, diagnostics, line facts | `text`, `lex` | `core.parse` | `reference.jsonl` | corpus + 900 generated programs, 3 dialects |
| Decoding files | `text::decode` | file loader | `decoding.jsonl` | edge cases of every encoding |
| Search and navigation | `query` | `ops.find`, editor tool, mode and block stops | `queries.jsonl` | corpus + 450 generated programs, 3 dialects |
| Modal state of every line | `state` (feature `state`) | `core.state.iter_states` | `states.jsonl` | corpus + 750 generated programs, 5 dialects |
| Path length of every motion line, and totals | `path` (feature `state`) | `ops.path.PathMeter` | `paths.jsonl` | corpus + 1000 generated programs rich in arcs (`I J K` and `R`, three planes, helical, incremental), 5 dialects, 0–6 decimals |
| Dialects | `Dialect`, TOML files | machine profiles | `tests/data/nctab-profiles/` | the five built-in profiles |
| Lint diagnostics, with their serialised fields | `lint` | `check.rules.check_program` | `lints.jsonl` | corpus + 600 generated programs, 5 dialects |

Not compared: the lint rules beyond nctab's ([N-7](spec/lint.md)), which nctab
does not have.

## How a difference is recorded

1. The rule in the specification says what nclex does and marks the difference
   (**Deviation** in the lexical and query specifications, section 5 of the
   state specification).
2. It gets an entry below with an identifier that never changes or gets reused.
3. The differential test either keeps its inputs outside the difference (and
   says so) or maps the reference's result to what nclex specifies; it never
   skips a mismatch it cannot explain.

**Kind:** *limit*: nclex has a bound nctab has not; *deliberate*: nclex
chose differently and keeps it; *align nctab*: nctab is expected to change to
the nclex behaviour.

## Differences

| ID | Area | nctab | nclex | Kind | Rule | In the differential test |
|---|---|---|---|---|---|---|
| C-1 | Whitespace | Any Unicode space (`str.isspace`) | Space, tab, vertical tab, form feed only | align nctab | [L-2.1](spec/lexical.md) | Inputs are ASCII |
| C-2 | Letters and digits | Any Unicode letter or digit | ASCII only; others are `unexpected-char` | deliberate | [L-2.2](spec/lexical.md) | Inputs are ASCII |
| C-3 | `#` without a variable | Not content, so a later `/1` is a block skip | Content, like every `Other` token | align nctab | [L-4, Q3](spec/lexical.md) | Inputs always follow `#` with a variable |
| C-4 | Size of numbers | Unbounded | At most 18 digits; more is `number-out-of-range` and keeps only its text | limit | [L-5.2](spec/lexical.md) | An out-of-range word is compared by its written digits (the corpus has one) |
| C-5 | Block numbers over 18 digits | Gives the value | No block number | limit | [L-5.2, section 8](spec/lexical.md) | Generated numbers have at most 18 digits |
| C-6 | Case-insensitive search | Folds non-ASCII letters too | Folds ASCII only | deliberate | [S-2.2](spec/query.md) | Query literals are ASCII |
| C-7 | Word conditions | Compares numbers of any size | A number over 18 digits never satisfies `value`, `min`, `max` | limit | [S-2.4](spec/query.md) | Generated numbers have at most 18 digits |
| C-8 | `Query::code` | Accepts any number of digits | Refuses a code over 18 digits (`bad-code`) | limit | [S-2.5](spec/query.md) | Codes are short |
| C-9 | Modal values over 18 digits | Used as written | A G or M code has no effect; a tool, offset, feed, speed or axis value becomes unknown; an incremental sum that does not fit becomes unknown | limit | [M-5.1](spec/state.md) | Reference values over 18 digits are compared as unknown |
| C-10 | Planes in a dialect file | Any two letters | `XY`, `ZX`, `YZ`; others are refused | deliberate | [M-5.2](spec/state.md) | Built-in profiles only |
| C-11 | Block number in the state walk | Leaves out `N` words | Leaves out words with the dialect's block address (`N` in every built-in dialect) | deliberate | [M-5.4](spec/state.md) | Built-in dialects only |
| C-12 | Distance-mode codes | Switches only on `G90`/`G91`, and only when the profile names exactly those | Switches on whatever codes the dialect maps (built-in: `G90`/`G91`) | deliberate | [M-1.1, M-1.4](spec/state.md) | Built-in dialects only |
| C-13 | Square roots and `atan2` in path lengths | `Decimal.sqrt` to 28 digits; the C library's `atan2` | Exact square roots; `libm`'s `atan2`; every other float step of an arc is nctab's, in the same order | deliberate | [M-5.3](spec/state.md) | None found; every measured line and the totals are compared |
| C-14 | `R`, `I`, `J`, `K` over 18 digits | Used as written | The arc is not measured (*range*) | limit | [M-5.1](spec/state.md) | Generated numbers have at most 18 digits |
| C-15 | `R` arcs whose chord exceeds the diameter | Not measured unless the excess is float noise | Measured as a half circle when the half chord exceeds `\|R\|` by at most the dialect's arc tolerance for the line's units (0.002 mm or 0.0002 in built in); the file keys are nclex's own | deliberate | [M-1.5, M-4.5, M-5.5](spec/state.md) | The test sets the tolerance to 0 in both units |
| C-16 | Lint of an `R` arc with an expression | Goes on as an `I J K` arc with no centre words: the start point is the centre, and it may report `arc-radius-mismatch` | Nothing more on that line | deliberate | [N-6.2](spec/lint.md) | Programs with an `R` expression are left out |
| C-17 | `arc-r-too-small` | Reported unless the excess is float noise | Not reported when the half chord exceeds `\|R\|` by at most the dialect's arc tolerance (as C-15) | deliberate | [N-6.3](spec/lint.md) | The test sets the tolerance to 0 in both units |
| C-18 | `arc-radius-mismatch` | Both radii by `Decimal.sqrt` to 28 digits, subtracted, compared and rounded | The exact difference, compared exactly and rounded exactly, ties to even | deliberate | [N-6.4](spec/lint.md) | None found; every finding is compared |
| C-19 | Units before the first units code | Unknown; the profile's `units` is read and not used | The dialect's default units; under the adapter, the profile's `units` | deliberate | [M-2.2, M-5.6](spec/state.md) | Where nctab's units are unknown, nclex's must be the dialect's default units |
| C-20 | Radius tolerance of `I J K` arcs | 0.001 whatever the units (`--arc-tolerance`) | The dialect's for the line's units: 0.003 mm and 0.0003 in built in | deliberate | [N-1.4, N-6.7](spec/lint.md) | The test gives both units nctab's 0.001 |
| C-21 | Message of `arc-radius-mismatch` | The difference to 4 decimals | The difference to one decimal more than the tolerance (4 to 12), then the tolerance: `…differ by 0.0031, more than the tolerance 0.003` | deliberate | [N-5.1, N-6.7](spec/lint.md) | The test compares the message without the tolerance; with nctab's 0.001 both have 4 decimals |
| C-22 | Axis words that are not a move | Every code's axis words move the axes, but a reference return's | A code's effect of the axis-words group decides: `no-move`, `call` or `set-position`, which nctab has not | deliberate | [M-2.6, M-2.7](spec/state.md), [D-1.4](spec/dialect.md) | nctab's profiles under the adapter have none of the three |
| C-23 | Incremental addresses and the feed mode at the start | `U` and `W` are axes of their own, which the distance mode moves; feed per minute at the start | A dialect's incremental addresses move their axis by their value in either distance mode; the dialect's default feed mode, per revolution in `fanuc-turn` | deliberate | [D-1.7](spec/dialect.md), [M-2.2, M-2.6](spec/state.md) | nctab's profiles under the adapter have no incremental address and start in feed per minute (D-6.2) |
| C-24 | Word roles without an address | Every profile names five word addresses; a lathe's `D` and `H` are offset numbers | A role may have no address; `fanuc-turn` has no offset words, as its `T` word gives the offset number, and its `H` moves `C` | deliberate | [M-1.2](spec/state.md), [N-4](spec/lint.md) | nctab's profiles under the adapter keep all five addresses (D-6.2) |
| C-25 | Moves of axes other than `X`, `Y`, `Z` | Measured by `X`, `Y`, `Z` alone: a turn of `A` adds 0 | A line in which another axis moves is not measured (reason *axis*): its share of the length depends on the machine | deliberate | [M-4.2, M-4.8](spec/state.md) | The differential test leaves such lines out of the path comparison |
| C-26 | The speed word and the `T` word | `S` is the spindle speed in every block; `T0303` is tool 303 | The speed group (`G96`, `G97`, `G50 S`) says what `S` is, and a dialect's tool offset digits split `T0303` into tool 3 and offset 3 | deliberate | [M-2.5](spec/state.md), [D-1.4, D-1.8](spec/dialect.md) | nctab's profiles under the adapter have neither (D-6.2) |
| C-27 | Feed and speed words with an expression | `F#1` and `S#1` leave the feed and the speed as they were | They make them unknown, as a tool or offset word with an expression does in both | deliberate | [M-2.5, M-5.7](spec/state.md) | Where the last feed or speed word has an expression, nclex's value must be unknown |
| C-28 | `feed-missing` after a feed word with an expression | Reported: its state has no feed | Not reported: a feed word is in effect, its value unknown | deliberate | [N-4.6, N-6.12](spec/lint.md) | nctab's finding must be absent from nclex when a feed word with an expression is in effect |
| C-29 | Macro variables with a name | A `#` before a name is `bad-macro`, and `[#_ALM]=100` gives `unexpected-char` for each character it cannot read | `[#_ALM]=100` is a macro statement in every dialect, and `#_OFSX` is a variable when the dialect gives the name | deliberate | [L-4.6](spec/lexical.md), [D-1.9](spec/dialect.md) | The reference data has no named variables; nctab's profiles under the adapter give none (D-6.2) |
| C-30 | `WH`, the short form of `WHILE` | `WH [ #1 LT 6 ] DO1` gives `word-no-value` for `WH` and `LT`, and `unexpected-char` for what lies between | A macro statement, as with `WHILE`, when `[` follows | deliberate | [L-4.7](spec/lexical.md) | The reference data has no `WH` before `[` |
| C-31 | Axis words beside a `G` code the dialect does not know | A move, as with any code: `G100 X0 Y0` is at X0 Y0 | The axes they name are unknown until the next absolute move, when the table of `G` codes is complete and no code of the line sets a motion mode or takes the axis words | deliberate | [M-2.6](spec/state.md) | In the states, nclex's named axes must be unknown on such a line, and an axis is compared again once nclex knows it; the reference paths and lints have no such line |

## Differences of form

These are not differences of behaviour: both give the same information, in the
shape each language expects.

- **Positions** are byte offsets in nclex and character offsets in nctab; the
  differential test converts.
- **Numbers** are nclex `Decimal`s (fixed point, 18 digits, written scale kept)
  and Python `Decimal`s in nctab. Equal values compare equal; the differential
  test compares values, not texts.
- **Dialect files** use nctab's profile keys. nclex ignores the keys it does not
  use (`label`, `toolchange_patterns`, `gcodes`, …), so an nctab profile loads
  as an nclex dialect; a file nclex writes holds only the keys it uses.
  From 0.4 nclex has its own file form and reads nctab's profiles through an
  adapter ([dialect specification](spec/dialect.md), D-6, D-7).

## Open questions shared with nctab

- [Q1](spec/lexical.md): an unclosed `[` in a word has no diagnostic in either;
  proposed `unclosed-bracket` in both.
- [Q2](spec/lexical.md): a skip mark after content is `unexpected-char`; a
  dedicated diagnostic is proposed.

## Specifications

[Lexical](spec/lexical.md) · [Program store](spec/program.md) ·
[Streaming and decoding](spec/stream.md) · [Queries](spec/query.md) ·
[Modal state](spec/state.md) · [Dialects](spec/dialect.md) (draft) ·
[Lint](spec/lint.md) (draft)
