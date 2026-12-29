# Lexical specification

Status: **normative**; sections 1–5 and 7 since M1 (0.1.0), section 6 (line
facts) since M2. Tests are written from this document: every rule has an
identifier (`L-…`) and every example is a test vector. A change in behaviour
changes this document first, in the same pull request as the failing test.

The behaviour matches the tokeniser of [nctab](https://github.com/0ndrec/nctab)
(`nctab.core.parse._tokenize_slow`), which is the reference for differential tests,
except where a rule is marked **Deviation**. Every deviation is also listed in
[compatibility with nctab](../compatibility.md).

## 1. Programs and lines

**L-1.1 Line terminators.** A program is split into lines at `\r\n`, `\n` and `\r`,
tried in that order at each position. Each line keeps its terminator; the last line
has an empty terminator when the text does not end with one.

**L-1.2 Empty input.** The empty program has exactly one line: empty content, empty
terminator. Text ending in a terminator has no extra empty line after it.

**L-1.3 Round-trip.** For every input, concatenating each line's content and
terminator gives the input back (goal G1).

| Input | Lines (content, terminator) |
|---|---|
| `""` | `("", "")` |
| `"a"` | `("a", "")` |
| `"a\n"` | `("a", "\n")` |
| `"a\r\nb\r"` | `("a", "\r\n")`, `("b", "\r")` |
| `"\n\n"` | `("", "\n")`, `("", "\n")` |

## 2. Character classes

**L-2.1 Whitespace** is space (U+0020), tab (U+0009), vertical tab (U+000B) and
form feed (U+000C).
**Deviation:** the reference uses Python `str.isspace`, which also accepts other
Unicode spaces. nclex is defined over ASCII; the reference will be aligned.

**L-2.2 Letters** are ASCII `A–Z` and `a–z`. **Digits** are ASCII `0–9`.
**Deviation:** the reference accepts any Unicode letter or digit (`str.isalpha`,
`str.isdigit`). A non-ASCII character is `unexpected-char` in nclex (L-4.10).

## 3. Dialect inputs

The lexer reads these fields of the dialect:

| Field | Meaning | Built-in value |
|---|---|---|
| `paren_comments` | `( … )` is a comment | all except `siemens-iso` |
| `semicolon_comments` | `;` starts a comment to end of line | all |
| `skip_mark` | block-skip character | `/` |
| `program_delimiters` | characters that delimit the program | `%` |
| `block_address` | address of block numbers | `N` |
| variable names | names a variable may have without brackets ([D-1.9](dialect.md)) | none |

The line facts (section 6) also read:

| Field | Meaning | Built-in value |
|---|---|---|
| `axes` | addresses of axis words | `X Y Z A B C`; `fanuc-turn` `X Y Z B C`; `generic-iso` `X Y Z A B C U V W` |
| incremental addresses | addresses of axis words that move an axis by their value ([D-1.7](dialect.md)) | `fanuc-turn` `U V W`, for `X Y Z`; none in the others |

## 4. Tokens of a line

A line's content is split, left to right, into tokens. At each position the first
matching rule below wins. Every character belongs to exactly one token.

Token kinds: `Word`, `Space`, `Comment`, `Skip`, `Delimiter`, `Macro`, `Other`.

A line has **content** once any token other than `Space` or `Skip` has been produced.
**Deviation:** the reference does not count the `Other` token of a `#` without a
variable (L-4.6) as content (Q3).

**L-4.1 Space.** A maximal run of whitespace is one `Space` token.

**L-4.2 Semicolon comment.** With `semicolon_comments`, `;` starts a `Comment` that
runs to the end of the line, including any `(` or `)` inside it.

**L-4.3 Parenthesis comment.** With `paren_comments`, `(` starts a `Comment` that ends
at the first following `)`, inclusive. Comments do not nest. If there is no `)`, the
comment runs to the end of the line and the diagnostic `unclosed-comment` is reported.

**L-4.4 Block skip.** Before the line has content, `skip_mark` followed by at most one
digit is a `Skip` token (`/`, `/3`). After content, `skip_mark` is not special.

**L-4.5 Delimiter.** A character in `program_delimiters` is a one-character
`Delimiter` token.

**L-4.6 Macro variable statement.** A *variable* is one of:

- `#` + digits: `#100`;
- `#[` … the matching `]` (brackets nest; an unclosed bracket extends to the end
  of the line): `#[#1+2]`;
- `#` + one of the dialect's variable names ([D-1.9](dialect.md)), in either
  case, with the bracketed group that directly follows it, if one does:
  `#_OFSX`, `#_OFSX[2]`. Of several names that match, the longest is taken, and
  what follows it is read as what it is: with the name `_OFSX`, `#_OFSXY5.` is
  the variable `#_OFSX` and then `Y5.`

A variable starts a `Macro` token. If whitespace and then `=` follow,
the token extends over the right-hand side: up to the start of a comment allowed by
the dialect or the end of the line, skipping over bracketed groups; trailing
whitespace is left to a following `Space` token.
`#` that starts none of these is an `Other` token with diagnostic `bad-macro`: a
name without brackets that the dialect does not give is reported, never guessed,
as nothing in the text says where it ends.

An assignment may also have its variable's name in brackets: `[#_ALM]=100`. `[`,
`#`, a name, `]` and then `=` start a `Macro` token that extends over the
right-hand side in the same way. The name is a letter or `_` and then letters,
digits and `_`; a closed bracketed group with no brackets in it may directly
follow it (`[#_OFSX[2]]=1`), and whitespace may stand after the first bracket and before
the last, and before `=`. The brackets say where the name ends, so it is read in
every dialect, whether or not the dialect gives it: nclex does not know which
names a control has. Any other `[` that starts a token is read by L-4.11.
**Deviation:** the reference reads no names ([C-29](../compatibility.md)).

**L-4.7 Macro keyword statement.** A keyword `IF`, `WHILE`, `GOTO`, `GO TO` (any
whitespace between), `DO`, `END`, `THEN` or `ELSE`, matched case-insensitively and
followed by a digit, `[`, whitespace, `#` or the end of the line, starts a `Macro`
token that runs like a right-hand side (L-4.6). This rule does not apply when the
first letter alone forms a word (L-4.8): `D01` is a word, `DO1` is a macro.
`WH`, matched the same way and followed by optional whitespace and `[`, is such a
keyword too: Haas writes the loop `WH [ #100 LT 6 ] DO1` (Haas, *Macro Programming
Information*, 2017, "Macro statements"). Before anything else `WH` is read by
L-4.10. It is read in every dialect, as the other keywords are.
**Deviation:** the reference does not read `WH` ([C-30](../compatibility.md)).

**L-4.8 Numeric word.** A letter, then optional whitespace, an optional sign `+`/`-`,
and a number `digits[.digits]` or `.digits`, is a `Word`. Its address is the letter
in upper case; its value is the number (sign included); its text is everything from
the letter to the last digit or point.

**L-4.9 Macro-valued word.** A letter followed by an optional sign and then `#`
variable (L-4.6) or a bracketed expression `[` … `]` is a `Word` whose value is that
text (not a number). An unclosed bracket extends to the end of the line.

**L-4.10 Word without value.** A run of letters matching none of the above is an
`Other` token with diagnostic `word-no-value`.

**L-4.11 Anything else.** Any other single character is an `Other` token with
diagnostic `unexpected-char`.

## 5. Values

**L-5.1** A numeric value is stored exactly as written: sign, integer digits,
fraction digits and whether a decimal point was present. `X010.500`, `X10.5` and
`X+10.50` are three different texts with numerically equal values.

**L-5.2** A value fits the fixed-point type when its digits, without leading
zeros, number at most 18, and it has at most 18 fraction digits
(`999999999999999999`, `0.000000000000000001`, `1.00000000000000000`). A word
whose value does not fit keeps its text, has no numeric value, and gets the
diagnostic `number-out-of-range`. **Deviation:** the reference has no limit.

**L-5.3** Numeric values compare, and are equal, by value: `10.5 = 10.500`,
`0 = -0`. The value prints with its written number of fraction digits and no
leading zeros, `+` sign or trailing point: `010.500` → `10.500`, `-.5` → `-0.5`,
`2.` → `2`.

## 6. Line facts

Line facts are computed from the tokens of one line in a single pass, without
allocation. *Block-number words* are all `Word` tokens whose address is
`block_address`; the other words are the line's *words*.

**L-6.1 Block number.** The value of the first block-number word, if that value is
a number with an integer value (`N10`, `N2.`, `N-5`); otherwise none (`N1.5`,
`N#1`, a number out of range). Later block-number words are ignored.

**L-6.2 Block skip.** A line is skipped when it contains a `Skip` token. Its skip
level is the digit of the first `Skip` token (`/3` → 3); a mark without a digit
(`/`) has no level, which controls read as their default level (1 on Fanuc).

**L-6.3 Line kind**, first match wins:

| Kind | When |
|---|---|
| `blank` | no tokens other than `Space` |
| `header` | contains a `Delimiter` |
| `comment` | no words, a `Comment`, and no `Other` or `Macro` |
| `other` | no words |
| `header` | every word has address `O` |
| `motion` | an axis word: a word whose address is one of `axes` or an incremental address ([D-1.7](dialect.md)); or a `G` word whose code has the effect `rapid`, `linear`, `arc-cw` or `arc-ccw` in the dialect ([D-1.4](dialect.md)) |
| `prep` | a `G` word |
| `mcode` | an `M` word |
| `other` | otherwise |

Addresses compare in upper case (`x1` is an axis word). A `G` word whose value
is a number has that value as its code, so `G1.0` and `G01` have the code 1; an
expression (`G#1`) has no code. In the built-in dialects the motion codes are
`G0` to `G3`. The addresses `O`, `G` and `M` are fixed, not dialect fields.

## 7. Diagnostics

| Code | Rule | Severity |
|---|---|---|
| `unclosed-comment` | L-4.3 | warning |
| `bad-macro` | L-4.6 | warning |
| `word-no-value` | L-4.10 | warning |
| `unexpected-char` | L-4.11 | warning |
| `number-out-of-range` | L-5.2 | warning |

Codes are stable public identifiers. Every diagnostic carries the byte span of the
token it concerns.

A severity is one of error, warning and info, in that order of rank, and there
are no others. Lint's diagnostics have the same severities
([lint N-2.1](lint.md)); the lexer reports only warnings.

## 8. Test vectors (dialect `fanuc-mill`)

Token notation: `Word(address, value, "text")`, `Kind("text")`; numeric values are
shown as they print (L-5.3), expression values in quotes, and `Space` stands for
`Space(" ")`. These were produced by the reference tokeniser and are the first
tests of M1 (`tests/spec_lexical.rs`).

| # | Line | Tokens | Kind | Block | Diagnostics |
|---|---|---|---|---|---|
| V1 | `N10 G01 X-1.5 Y.5 Z 2. F300` | `Word(N,10,"N10")` `Space` `Word(G,1,"G01")` `Space` `Word(X,-1.5,"X-1.5")` `Space` `Word(Y,0.5,"Y.5")` `Space` `Word(Z,2,"Z 2.")` `Space` `Word(F,300,"F300")` | motion | 10 | — |
| V2 | `X+.5 Y010.500` | `Word(X,0.5,"X+.5")` `Space` `Word(Y,10.500,"Y010.500")` | motion | — | — |
| V3 | `G1X1` | `Word(G,1,"G1")` `Word(X,1,"X1")` | motion | — | — |
| V4 | `(unclosed` | `Comment("(unclosed")` | comment | — | `unclosed-comment` |
| V5 | `X1 ; note (x)` | `Word(X,1,"X1")` `Space` `Comment("; note (x)")` | motion | — | — |
| V6 | `/N10 X1` | `Skip("/")` `Word(N,10,"N10")` `Space` `Word(X,1,"X1")` | motion, skipped | 10 | — |
| V7 | `/3 X1` | `Skip("/3")` `Space` `Word(X,1,"X1")` | motion, skipped | — | — |
| V8 | `X1 /2` | `Word(X,1,"X1")` `Space` `Other("/")` `Other("2")` | motion | — | `unexpected-char` ×2 |
| V9 | `%` | `Delimiter("%")` | header | — | — |
| V10 | `#100=#101+1 (c)` | `Macro("#100=#101+1")` `Space` `Comment("(c)")` | other | — | — |
| V11 | `#` | `Other("#")` | other | — | `bad-macro` |
| V12 | `IF[#1GT0]GOTO10` | `Macro("IF[#1GT0]GOTO10")` | other | — | — |
| V13 | `GO TO 10` | `Macro("GO TO 10")` | other | — | — |
| V14 | `DO1` | `Macro("DO1")` | other | — | — |
| V15 | `D01` | `Word(D,1,"D01")` | other | — | — |
| V16 | `X-#100` | `Word(X,"-#100","X-#100")` | motion | — | — |
| V17 | `X[#1+2]` | `Word(X,"[#1+2]","X[#1+2]")` | motion | — | — |
| V18 | `ABC` | `Other("ABC")` | other | — | `word-no-value` |
| V19 | `N1.5` | `Word(N,1.5,"N1.5")` | other | — | — |
| V20 | `@` | `Other("@")` | other | — | `unexpected-char` |
| V21 | `X1\tY2` | `Word(X,1,"X1")` `Space("\t")` `Word(Y,2,"Y2")` | motion | — | — |
| V22 | `#1=[#2+[#3]] ;c` | `Macro("#1=[#2+[#3]]")` `Space` `Comment(";c")` | other | — | — |
| V23 | `X[#1` | `Word(X,"[#1","X[#1")` | motion | — | — |

Named variables (L-4.6), which the reference does not read; dialect `fanuc-mill`
with the variable name `_OFSX`:

| # | Line | Tokens | Kind | Block | Diagnostics |
|---|---|---|---|---|---|
| V24 | `#_OFSX=1. (c)` | `Macro("#_OFSX=1.")` `Space` `Comment("(c)")` | other | — | — |
| V25 | `X#_OFSXY5.` | `Word(X,"#_OFSX","X#_OFSX")` `Word(Y,5,"Y5.")` | motion | — | — |
| V26 | `#_OFSZ` | `Other("#")` `Other("_")` `Other("OFSZ")` | other | — | `bad-macro`, `unexpected-char`, `word-no-value` |
| V27 | `[#_ALM]=100(WIDE)` | `Macro("[#_ALM]=100")` `Comment("(WIDE)")` | other | — | — |

The short form of `WHILE` (L-4.7), which the reference does not read either:

| # | Line | Tokens | Kind | Block | Diagnostics |
|---|---|---|---|---|---|
| V28 | `WH [ #100 LT 6 ] DO1 (c)` | `Macro("WH [ #100 LT 6 ] DO1")` `Space` `Comment("(c)")` | other | — | — |

Line facts (section 6), dialect `fanuc-mill` unless noted; produced by the
reference (`tests/spec_line_facts.rs`):

| # | Line | Kind | Block | Skip |
|---|---|---|---|---|
| F1 | *(empty)* | blank | — | — |
| F2 | `  \t` | blank | — | — |
| F3 | `/` | other | — | no level |
| F4 | `N10` | other | 10 | — |
| F5 | `N10 (c)` | comment | 10 | — |
| F6 | `N10 ;c` | comment | 10 | — |
| F7 | `N10 #1=2 (c)` | other | 10 | — |
| F8 | `N10 @` | other | 10 | — |
| F9 | `O1000 (PART)` | header | — | — |
| F10 | `N5 O1000` | header | 5 | — |
| F11 | `% (x)` | header | — | — |
| F12 | `O1 X1` | motion | — | — |
| F13 | `N10 N20 X1` | motion | 10 | — |
| F14 | `N-5 X1` | motion | -5 | — |
| F15 | `N#1 X1` | motion | — | — |
| F16 | `N2. G1.0` | motion | 2 | — |
| F17 | `g0` | motion | — | — |
| F18 | `x1` | motion | — | — |
| F19 | `G04 P1` | prep | — | — |
| F20 | `G#1` | prep | — | — |
| F21 | `T1 M06` | mcode | — | — |
| F22 | `S1000` | other | — | — |
| F23 | `U1` | other | — | — |
| F24 | `U1` (`fanuc-turn`) | motion | — | — |
| F25 | `/ /3 X1` | motion | — | no level |
| F26 | `/3 /2 X1` | motion | — | 3 |
| F27 | `(c)` (`siemens-iso`) | other | — | — |

**Deviation (L-5.2).** A block number of more than 18 digits is out of range in
nclex and gives no block number; the reference, which has no digit limit, gives
its value.

## 9. Open questions

- **Q1.** An unclosed `[` in a word (V23) produces no diagnostic in the reference.
  Proposal: add `unclosed-bracket` in nclex and in the reference together.
- **Q2.** Should `skip_mark` after content (V8) be a dedicated diagnostic rather than
  `unexpected-char`? It is a common hand-editing mistake.
- **Q3.** In the reference, a `#` without a variable is not content, so `# /1`
  lexes `/1` as block skip. nclex treats it as content like every other `Other`
  token; the reference will be aligned.
