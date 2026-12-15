# Evolving the dialect file form

Research for milestone M4 ([roadmap](../roadmap.md)), 2026-12-07. It answers
one question: how nclex can move to the dialect file form of the
[dialect specification](../spec/dialect.md) without breaking the files that
nclex 0.3 reads, and what LinuxCNC's configuration teaches about it.

## What would break

A new file form can break three different things, and they are independent:

1. **Reading:** a file that loads in 0.3 no longer loads, or loads into a
   different dialect.
2. **Writing:** a program that writes a dialect gets another text.
3. **The Rust API:** `Dialect::effect` returns one effect, while a code may
   have several (D-1.4); builders accept what D-2 refuses.

Only the first hurts users who never touch code, and it is the one that can be
avoided. The third breaks in 0.4 whatever the file form, because lint needs the
new model.

## LinuxCNC

LinuxCNC configures a machine with an INI file plus files it names (HAL files,
the tool table, the parameter file). What it does, from its
[INI documentation](https://linuxcnc.org/docs/html/config/ini-config.html),
[remap documentation](https://linuxcnc.org/docs/html/remap/remap.html) and the
`update_ini` script (`src/emc/ini/update_ini.py`, read for behaviour only; GPL):

| Practice | LinuxCNC | Lesson for nclex |
|---|---|---|
| Version in the file | `[EMC] VERSION = 1.1`; a missing version counts as the oldest | Dispatch on an explicit version; give a missing one a fixed meaning |
| Big changes | Done once by a converter (`update_ini`) at start-up: a dialog asks Yes / No / Cancel, the old files are copied to `<name>.old` first, then rewritten in place | Convert, do not read two forms forever; never convert silently |
| Retiring a key | `FEATURES` bitmask replaced by one key per flag; the converter splits it; the old key later "no longer works" | Deprecate, convert, then remove at a stated version |
| Tightening | In 2.9 an invalid `[TASK] INTERPRETER` stops start-up instead of falling back; listed in the update notes with the fix | Stricter checks are breaking changes, announced with their fix |
| Leniency | Custom keys allowed; of two uncommented duplicates the first wins; unknown keys are not reported | The cost nclex avoids: a typo is silently a default |
| Composition | `#INCLUDE`, one level only; files named by keys | Bounded composition: nclex's `base` names only a built-in dialect |
| New codes | `REMAP` adds a code only in an unallocated slot (or one of a short list: `T`, `M6`, `M61`, `S`, `F`, …); a built-in G code cannot be redefined | Adding codes is safe; redefining one deserves a separate, visible key (`replace`) |
| Initial state | `RS274NGC_STARTUP_CODE = G17 G20 G40 …`: the start state is written in G code | A candidate for `default_units` and more: a start-up block read by nclex's own lexer and state walk |
| Tolerances | `CENTER_ARC_RADIUS_TOLERANCE_INCH` (0.00005) and `_MM` (0.00127): one key per unit system | Confirms per-unit tolerances (roadmap, Units) |

## Other tools

- **Cargo** has `edition` per package: a missing edition means 2015 forever, a
  new edition is opt-in, and `cargo fix --edition` converts. Unknown manifest
  keys are warnings.
- **Kubernetes** objects carry `apiVersion`; old versions are served and
  converted for a deprecation period, then removed.
- **serde** offers `deny_unknown_fields` and tagged enums, so a version key can
  choose the reader at no cost.

## Options

| | Option | Reading 0.3 files | Explicit and safe | Cost |
|---|---|---|---|---|
| A | New form only; old files through `dialect::nctab` (PR #19 as written) | Breaks: callers must change the function they call | Yes | Lowest |
| B | Version key: files with `format = 2` are the new form; files without it are the 0.3 form, deprecated, removed at 1.0 | Keeps working | Yes for the new form; the old form keeps its defaults | Two readers until 1.0 |
| C | Extend the 0.3 keys with optional new ones (`codes` next to `absolute`, `planes`) | Keeps working | No: two keys can say the same thing, and a precedence rule decides | Medium, lasting |
| D | Split by concern, as LinuxCNC: the 0.3 file stays; codes go to a second file attached explicitly | Keeps working | Partly: two files must agree | Medium |
| E | Converter: read any form, write the new one (an example program, as `update_ini`) | Complements A or B | Yes | Low |

C is ruled out: it is exactly the ambiguity the specification refuses. D
splits one dialect across files that can contradict each other.

## Decision

**B with E**, chosen on 2026-12-07 and specified in the
[dialect specification](../spec/dialect.md) (D-3.6, section 8).

- A file with `format = 2` is the form of the dialect specification, strict in
  every case of D-4.
- A file without `format` is the 0.3 form (nctab's keys plus `arc_tolerance`),
  read as in 0.3 except that an unknown key is refused, as nctab refuses it
  (D-3.6).
  Without that, a misspelt `format` would silently fall back to the old form
  and its defaults. Profiles with extra keys do not load in nctab either, so
  this tightening is a small, announced break.
- 0.4 writes the new form; reading and writing a 0.3 file converts it. An
  example program does it for a file, keeping the original, as `update_ini`
  does.
- The 0.3 form is deprecated in 0.4 and removed at 1.0, when the nctab adapter
  is the only reader of nctab's keys. (Done in 0.7, the last version before
  1.0 that may break: a file without `format` is refused, D-3.6.)

What still breaks in 0.4, whatever the file form: the Rust API of codes and
effects, and builders that refuse inconsistent dialects. None of the dialect
work fits a 0.3.x patch release.

Also from LinuxCNC, for the Units step: a start-up block (`startup = "G21 G17
G90"`) instead of a `default_units` key, and one tolerance per unit system.
