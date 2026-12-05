# Corpus

NC programs that the snapshot tests (`tests/corpus.rs`) lex with the `fanuc-mill`
dialect. Each file's bytes are kept exactly as committed (`.gitattributes`), line
endings included.

| File | Origin | What it exercises |
|---|---|---|
| `5axis_ac.nc` | nctab test suite (MIT, same author) | 5-axis milling with A/C rotary axes |
| `broken.nc` | nctab test suite | Deliberate mistakes: unclosed comment, conflicting arcs, repeated axes |
| `pocket.nc` | nctab test suite | 2.5D pocket with arcs and canned cycles |
| `turn_g71.nc` | nctab test suite | Turning with the G71 roughing cycle |
| `macro_b.nc` | written for nclex | Fanuc Macro B: variables, expressions, `WHILE`/`DO`/`END`, `IF`/`GOTO`/`THEN`, `GO TO` |
| `endings.nc` | written for nclex | `\r\n`, `\r` and `\n` endings, no final terminator, block-skip levels, tabs, lower case, number forms, out-of-range numbers, stray characters |

Proprietary programs are never added; reduce a failing program to a minimal
reproduction first.
