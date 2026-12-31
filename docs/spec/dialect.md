# Dialect specification

Status: **normative from M4** (0.4.0; files need the `serde` feature). The
dialect files of 0.3, without `format`, are refused from 0.7 (D-3.6).

A dialect is everything nclex knows about one family of controls: how its text
is written, which codes it knows and what they do, and what it tolerates. This
specification defines the dialect value, the file a user writes, the built-in
dialects and where their data comes from, and how nctab's machine profiles are
read.

Three principles decide every rule below:

- **Explicit.** A file says everything it means. There are no hidden defaults:
  a dialect file is either complete or names, by revision, the built-in dialect
  it starts from.
- **One meaning.** A file that could be read in two ways, or that contradicts
  itself, is refused with an error that names the place and says how to fix it.
  Nothing is overwritten, merged or ignored silently.
- **Sourced.** The data of the built-in dialects comes from documents about the
  controls, cited per code, not from another program.
- **Versioned.** A file says which form it is written in (`format = 2`); a
  file without it is refused, not guessed at
  ([research](../research/dialect-files.md)).

## 1. The dialect

**D-1.1 Fields.** A dialect has:

| Field | Meaning | Specified in |
|---|---|---|
| name | identifies the dialect in messages (`unknown-code`) | D-1.2 |
| comment forms | `;` to end of line, `( … )`, or both | [L-3](lexical.md) |
| program delimiters | characters that delimit the program | L-3 |
| block skip | the block-skip character, or none | L-3 |
| block address | the address of block numbers | L-3 |
| axes | the addresses of axis words | L-3 |
| incremental addresses | for some axes, a second address whose words move the axis by their value in either distance mode (D-1.7) | [M-2.6](state.md) |
| word addresses | tool, radius offset, length offset, feed, speed: each a letter, or none for a control without such a word | [M-1.2](state.md) |
| tool offset digits | how many of the lowest digits of a tool word are the offset number, 1 to 3, or none (D-1.8) | [M-2.5](state.md) |
| variable names | the names a macro variable may have without brackets, or none (D-1.9) | [L-4.6](lexical.md) |
| arc centres | `I J K` as offsets from the start point, or absolute | M-1.3 |
| arc tolerances | for each unit system, how far an `R` arc's half chord may exceed `\|R\|` | M-1.5 |
| radius tolerances | for each unit system, how far an `I J K` arc's end radius may differ from its start radius | [N-1.4](lint.md) |
| default units | millimetres or inches: the units of the lines before the first code that sets them | M-2.2 |
| default plane | XY, ZX or YZ: the plane of the lines before the first code that sets it | M-2.2 |
| default feed mode | per minute or per revolution: the feed mode of the lines before the first code that sets it | M-2.2 |
| codes | the G and M codes the control knows (D-1.3) | |
| complete tables | the addresses whose code table lists every code the control knows (D-1.3) | N-3.3 |
| M codes per block | the most `M` words a block may have, or no limit (D-1.5) | [N-7.4](lint.md) |
| implied point | the addresses whose numbers without a decimal point the control reads in its least input increment (D-1.6) | N-7.5 |

**D-1.2 Name.** A name is 1 to 64 characters from `a–z`, `0–9` and `-`,
starting with a letter. The names of the built-in dialects (D-5.1) are theirs:
a dialect built or loaded by a user cannot take one.

**D-1.3 Codes.** For each of the addresses `G` and `M` a dialect has a table of
the codes the control knows. A code is a decimal value (`G1`, `G01` and `G1.0`
are one code; `G54.1` is another). Each code has:

- a list of **effects**, possibly empty, from D-1.4. Any code may have any
  effect, with one exception: `cycle` needs an integer code from 0 to 65535,
  as the state keeps a canned cycle by that number (M-2.1). Until 0.7.4 a code
  with a fraction (`G50.1`) or above 65535 had no effect;
- a **description**, optional: one line of text for people, 1 to 80
  characters, without control characters;
- **clamp axes**, exactly when the code has an effect of the axis clamp
  group (D-1.4): the axes of the dialect it clamps or unclamps, at least
  one, each once.

A code in the table is *known*; with no effects it changes no state. The table
serves the modal state (effects, M-1.1) and lint (`unknown-code`, N-3.3) alike,
so the two cannot disagree: a code with an effect is always known.

A table is either **complete**, listing every code the control knows, or not,
listing only the codes the dialect needs for their effects. The dialect says
which of `G` and `M` have complete tables; `unknown-code` judges only those
addresses, so a short table of effects never makes every other code a
warning.

**D-1.4 Effects.** The effects are those of M-1.1, each with a name for files
and a group:

| Group | Effects |
|---|---|
| motion | `rapid`, `linear`, `arc-cw`, `arc-ccw`, `cycle` (the code is the cycle), `cancel-cycle` |
| plane | `plane-xy`, `plane-zx`, `plane-yz` |
| distance | `absolute`, `incremental` |
| compensation | `comp-off`, `comp-left`, `comp-right` |
| length compensation | `length-comp-off`, `length-comp-positive`, `length-comp-negative` |
| units | `inch`, `mm` |
| feed mode | `feed-per-minute`, `feed-per-revolution` |
| speed | `speed-rpm`, `speed-surface`, `speed-limit` |
| axis words | `reference-return`, `no-move`, `call`, `set-position` |
| spindle | `spindle-cw`, `spindle-ccw`, `spindle-stop` |
| coolant | `coolant-on`, `coolant-off` |
| tool change | `tool-change` |
| program end | `program-end` |
| axis clamp | `axis-clamp`, `axis-unclamp` |

The effects of the axis-words group say what the axis words of a block are
when they are not a move to the point they name (M-2.6): `reference-return`,
the axes go to positions the program does not state; `no-move`, they are
arguments or settings (a dwell, offset data, a shift of the coordinate
systems) and no axis moves; `call`, they are the arguments of a macro or
subprogram, or of a cycle, that nclex does not follow, and every axis
position is unknown after the block; `set-position`, they give the current position new
coordinates, without a move. The group was named reference return until 0.7,
when it had no other effect.

The effects of the speed group say what the speed word of a block is
(M-2.5): `speed-rpm` and `speed-surface` set the speed mode, in which it is
the spindle speed in revolutions per minute or the surface speed, in metres
or feet per minute, that the control keeps by changing the spindle speed
(`G97` and `G96`); `speed-limit`, in its block only, makes it the highest
spindle speed the control allows (`G50 S` on a Fanuc lathe, `G92 S` on a
machining centre).

The effects of the axis clamp group, from 0.7.1, say that the code clamps
its clamp axes (D-1.3), as a brake holds a tilting table or a rotary axis
(`axis-clamp`), or releases them (`axis-unclamp`) (M-2.9); lint reports a move
of a clamped axis (N-7.6). A dialect gives them to the codes of a control on
which the program clamps and unclamps an axis itself. On a control that
releases the brake for a move of the axis by itself, the codes are known
without effects, so that no move is reported.

A code has at most one effect of each group (`M30` may stop the spindle and the
coolant and end the program; no code may both start and stop the spindle). Its
effects change different parts of the state, so their order does not matter;
`tool-change` and `program-end` change no state, and lint reads them (N-4.7,
N-4.8). These names are part of the public interface: one is never renamed or
given another meaning; new effects are added with new names.

What a code does is its effects alone: nclex reads no G or M code by its
number ([G4](../goals.md)). A control whose codes differ from the built-in
dialects' is described by data, a dialect value or file, never by a change to
nclex.

**D-1.5 M codes per block.** A dialect gives the most `M` words a block may
have, a number from 1 to 255, or no limit. A control that accepts fewer than a
block holds refuses the block, and lint reports it (N-7.4). With no limit, no
block is judged by its number of `M` words; a dialect with no source for the
limit of its control gives none.

**D-1.6 Implied point.** A dialect names the addresses on which its control
reads a number written without a decimal point in its least input increment,
which GOST 20999-83 calls an implied decimal point (section 3.1): on a control
whose increment is 0.001 mm, `X10` is 0.010 mm and `X10.` is 10 mm. The
addresses are letters, in upper case, other than `G` and `M`, whose words are
codes; none is named twice. The increment itself is not part of the dialect:
lint reports such a number whatever it is (N-7.5). A dialect with no source
for its control names none, and no built-in dialect names any: GOST leaves the
implied point to each control (3.1.3), and NIST RS274NGC v3 reads a number
without a point as written (3.3.2.1).

**D-1.7 Incremental addresses.** A dialect may give an axis a second address,
its incremental address, whose words move that axis by their value whatever
the distance mode. A lathe in FANUC's G code system A has no distance mode
and writes `U`, `W`, `V` and `H` for incremental moves of `X`, `Z`, `Y` and
`C` (FANUC's descriptions of the Series 0i-F, table 5.10 (a)). A word of an
incremental address is an axis word (L-6.3) of its axis (M-2.6); the address
itself is not an axis and has no position. A dialect with none, as every
dialect before 0.7, reads every axis word by the distance mode.

**D-1.8 Tool offset digits.** A control may read the lowest one, two or
three digits of a tool word as the offset number, and the digits before them
as the tool, by a parameter of the machine: a Fanuc lathe does (FANUC's
descriptions of the Series 0i-F, section 8.1), so `T0303` is tool 3 with
offset 3 when the setting is two digits. A dialect gives that number, 1 to
3, or none: the whole value is the tool, as every dialect before 0.7 reads
it. No built-in dialect has one, as it is a setting of each machine: a
file based on `fanuc-turn` gives the machine's (D-3.2).

**D-1.9 Variable names.** A program may write a macro variable by a name. In
brackets, `[#_ALM]` or `X[#_OFSX]`, the text says where the name ends, and
nclex reads any name in every dialect (L-4.6, L-4.9). Without brackets it does
not: `X#_OFSXY5.` is `X#_OFSX` and `Y5.` only for a control that knows
`_OFSX`. A dialect therefore gives the names that its control reads without
brackets, and no other is read so. A name is 1 to 64 ASCII letters, digits and
`_`, and does not start with a digit, as `#1` is a number; names are the same in
either case, and none is given twice. nclex keeps them in upper case. No
built-in dialect has any: no document found shows such a name without brackets,
and names may be of the machine's builder or of the shop. A dialect with none,
as every dialect before 0.7.3, reads none.

## 2. Consistency

**D-2.1 One role per character.** A character has at most one role in a
dialect. The addresses whose meaning the specifications fix (`G`, `M`, `O`,
`I`, `J`, `K`, `R`), the block address, the word addresses, the axes and
the incremental addresses are pairwise different letters; the axis of an
incremental address is one of the axes, and has one incremental address at
most; the block skip, the program delimiters and the
characters of its comment forms (`;`, or `(` and `)`) are pairwise different and none is a letter
or a digit. A list (axes, delimiters, comment forms) has no repeated item.

**D-2.2 Tolerances.** The arc and radius tolerances, one of each for
millimetres and one for inches, are decimals of at least 0.

**D-2.3 Everywhere.** These rules hold for every dialect value, however it was
made: a builder method (`with_axes`, `with_address`, `with_code`, …) that would
break one returns an error and leaves the dialect unchanged, and so does
loading a file (D-3, D-4). A change that moves a letter from one role to
another is made in two steps, through a letter that has none.

**D-2.4 Clamp axes.** The clamp axes of a code (D-1.3) are axes of the
dialect, and a code has them exactly when it has an effect of the axis clamp
group. An axis that a code clamps or unclamps stays an axis: as D-2.3 says
for every rule of this section, a builder that would remove it
(`with_axes`) is refused, and so is a code whose clamp axes are not axes.

## 3. Files

With the `serde` feature a dialect is read from and written to any serde
format; the examples are TOML. A file of format 2, the form this specification
defines, starts with `format = 2` and is one of two forms, complete or based
on a built-in dialect; a file without `format` is refused (D-3.6).

**D-3.1 Complete form.** `format` and every field of D-1.1 are present:

```toml
format = 2
name = "shop-lathe"
comment = [";", "()"]
program_delimiters = ["%"]
block_skip = "/"                 # "" for none
block_number = "N"
axes = ["X", "Z", "C"]
arc_centres = "incremental"      # or "absolute"
arc_tolerance_mm = "0.002"
arc_tolerance_inch = "0.0002"
radius_tolerance_mm = "0.003"
radius_tolerance_inch = "0.0003"
default_units = "mm"             # or "inch"
default_plane = "zx"             # or "xy", "yz"
complete_codes = []              # ["G", "M"] when the tables list every code

[words]                          # "" for a role the control has no word for
tool = "T"
radius_offset = "D"
length_offset = "H"
feed = "F"
speed = "S"

[codes.G]
"0"  = { effects = ["rapid"], description = "Rapid positioning" }
"1"  = { effects = ["linear"] }
"4"  = { description = "Dwell" }
"54.1" = {}

[codes.M]
"30" = { effects = ["spindle-stop", "program-end"], description = "End of program" }
```

`codes.G` and `codes.M` must both be present; either may be empty (`{}`).

An entry whose effects include one of the axis clamp group has the key
`clamp_axes`, the list of its clamp axes (D-1.3), and no other entry has it.
It comes after `effects`, here in a file based on a built-in dialect
(D-3.2):

```toml
[add.M]
"10" = { effects = ["axis-clamp"], clamp_axes = ["B"], description = "B-axis clamp" }
"11" = { effects = ["axis-unclamp"], clamp_axes = ["B"], description = "B-axis unclamp" }
```

`max_m_codes` (D-1.5), `implied_point` (D-1.6), `default_feed_mode`,
`incremental_addresses` (D-1.7), `tool_offset_digits` (D-1.8) and
`variable_names` (D-1.9) are the keys
a complete file may leave out: they came after 0.4, and a file of 0.4 has
none of them. The value of
`max_m_codes` is an integer from 0 to 255, 0 for no limit; no key is 0. The
value of `implied_point` is a list of letters; no key is `[]`. The value of
`default_feed_mode` is `"per-minute"` or `"per-revolution"`; no key is
`"per-minute"`. The value of `incremental_addresses` is a table from axes to
their incremental addresses; no key is `{}`. The value of
`tool_offset_digits` is an integer from 1 to 3; no key is none. The value of
`variable_names` is a list of names without `#`; no key is `[]`. They come
after `complete_codes`:

```toml
max_m_codes = 1                  # one M code per block; 0 for no limit
implied_point = ["X", "Z"]       # X10 is ten increments, X10. ten mm
default_feed_mode = "per-revolution"           # or "per-minute"
incremental_addresses = { X = "U", Z = "W" }   # U1. moves X by 1 in G90 too
tool_offset_digits = 2                         # T0303: tool 3, offset 3
variable_names = ["_OFSX", "_OFSZ"]            # X#_OFSX, as X[#_OFSX]
```

**D-3.2 Form based on a built-in dialect.** The file names a built-in dialect
and the revision of its data (D-5.3) it was written against, and then says
only what differs:

```toml
format = 2
name = "shop-vmc"
base = "fanuc-mill"
base_revision = 6
axes = ["X", "Y", "Z", "A"]      # replaces the base's list
default_units = "inch"

[add.G]
"43.4" = { description = "Tool centre point control" }

[replace.M]
"30" = { effects = ["spindle-stop", "coolant-off", "program-end"], description = "End of program" }

[remove]
G = ["15", "16"]
```

- `format`, `name`, `base` and `base_revision` are required.
- Any key of the complete form except `codes` may be given; it replaces the
  base's value whole. Nothing is merged: `axes` above is the whole list, and
  `words`, if given, has all five keys. Each tolerance key is a value of
  its own: `arc_tolerance_inch` alone changes the arc tolerance in inches
  only.
- `add` adds codes the base does not know; `replace` replaces whole the entry
  of a code the base knows (effects and description together); `remove` lists
  codes the base knows that this control does not. Each is optional and has
  the sub-tables `G` and `M`.

**D-3.3 Code keys.** A code is written as its value without the address, in its
shortest form: digits, with a fraction only if the value has one, no leading
zero before another digit, no trailing zero in the fraction (`"0"`, `"1"`,
`"54.1"`; not `"01"`, `"G1"`, `"54.10"`). In TOML a key with a point must be
quoted: an unquoted `54.1` is a table `54` holding `1`. Each value has exactly
one key, so a table cannot name a code twice.

**D-3.4 Decimals** (the tolerances) are strings of a decimal (`"0.002"`), never
numbers, so that they are read exactly as written. Each tolerance has one key
per unit system, `_mm` and `_inch`, as LinuxCNC has: one key holds one value.

**D-3.5 Writing.** A dialect is always written in the complete form of
format 2, with no `base`; this is how a dialect based on a built-in is frozen
(section 8). Keys come in the
order of D-3.1, codes in increasing value, effects in the order of D-1.4, and
every code key in its shortest form. `max_m_codes` is written only when the
dialect has a limit, `implied_point` only when it names an address,
`default_feed_mode` only when it is per revolution, and
`incremental_addresses` only when the dialect has an incremental address, its
axes in the order of `axes`, `tool_offset_digits` only when the dialect
has them, and `variable_names` only when it has any, in upper case and in the
order of their bytes, so that a dialect without them is written as 0.4 wrote it;
`clamp_axes` is written in the entries that have it, its axes in the order
of `axes`. Equal dialects give the same text, and a
written dialect reads back as an equal dialect, unless its name is one a file
cannot take (D-4, case 12): a built-in dialect, or a dialect read from nctab's
profiles under a built-in name.
Such a file is refused until it is given a name of its own.

**D-3.6 Files without `format`.** A file without the key `format` is refused
(D-4, case 1). Such a file is a file of nclex 0.3, which nclex 0.4 to 0.6 read
as nctab's profile keys plus `arc_tolerance`, or one of nctab's profiles: the
message says to convert the first once with the example `convert_dialect` of
nclex 0.6 (D-8.1), which writes it in format 2, and to read the second with
the adapter (D-6). Guessing the form from the keys would read a file with a
misspelt `format` as another form.

## 4. Refused files

Loading never repairs a file. Each case below is an error whose message names
the key or code concerned and, where there is one, the fix:

1. **Format**: no `format` (D-3.6), `format` that is not an integer, or
   another number than 2 (the message says which formats this nclex reads; a
   higher number needs a newer nclex).
2. **Unknown key**, at any level. A key of nctab's (`id`, `gcodes`, `mcodes`,
   `toolchange_patterns`) is told that nctab's profiles are read with the
   adapter (D-6). `arc_tolerance`, the key of 0.3, is told that format 2
   gives a tolerance per unit system, `arc_tolerance_mm` and
   `arc_tolerance_inch`.
3. **Missing key**: a field of the complete form, or `name`, `base`,
   `base_revision` of the based form, or one of the five keys of `words`,
   which gives `""` for a role without an address, so that no role is lost
   by a key left out.
4. **Mixed forms**: `codes` with `base`; `add`, `replace`, `remove` or
   `base_revision` without `base`.
5. **Unknown base**, or a **base revision** other than the current revision of
   that built-in dialect: the message gives both revisions and points to the
   changelog, which lists what changed; the user reviews the changes and
   updates `base_revision` (or freezes the dialect, D-3.5).
6. **Code key** that is not in shortest form (`"01"` → `"1"`), carries an
   address (`"G1"` → `"1"`), is not a decimal, or is an unquoted key with a
   point (the message shows the quoted key).
7. **Code conflicts** in the based form: `add` of a code the base knows (use
   `replace`); `replace` or `remove` of a code the base does not know; one code
   in two of `add`, `replace`, `remove`.
8. **Effects**: an unknown name, two effects of one group, a repeated effect,
   or `cycle` on a code with a fraction or above 65535. **Clamp axes**:
   an effect of the axis clamp group without `clamp_axes`, `clamp_axes`
   without one, or `clamp_axes` that is empty, repeats an axis or names a
   character that is not an axis of the dialect (D-2.4).
9. **Description** empty, longer than 80 characters, or with a control
   character.
10. **Complete tables** naming an address other than `G` and `M`, or one twice;
    **default units** other than `"mm"` and `"inch"`; a **default plane**
    other than `"xy"`, `"zx"` and `"yz"`; **`max_m_codes`** that is not an
    integer from 0 to 255; **`implied_point`** naming a character that is not
    a letter, or `G` or `M`, or one twice; **`incremental_addresses`** with a
    key or a value that is not one letter; a **default feed mode** other than
    `"per-minute"` and `"per-revolution"`; **`tool_offset_digits`** that is not
    an integer from 1 to 3; **`variable_names`** with a text that is not a
    name, or a name twice in either case (D-1.9).
11. **Decimals** written as numbers (the message shows the string form), or
   below 0.
12. **Name** that is not a valid name or is the name of a built-in dialect.
13. Any break of D-2 in the resulting dialect: two roles for one character, a
    repeated item in a list.

## 5. Built-in dialects

**D-5.1 The dialects.** nclex builds in `fanuc-mill`, `fanuc-turn`,
`haas-mill`, `siemens-iso` and `generic-iso`. Each is defined by a data file
in the repository, `data/dialects/<name>.toml`: the complete form (D-3.1) plus,
at the top, `revision`, and a `source` in each code entry that has a document
behind it (D-5.2). A test requires each built-in dialect to equal its data
file. The data files are not read at run time; the sources and revisions are
not part of the dialect value.

Revision 1 of each built-in dialect keeps the behaviour of 0.3 and adds the
dictionary nctab's profile of the same name has: its codes are those of that
profile's `gcodes` and `mcodes` and those of the M-1.1 table, with the effects
of M-1.1, both tables complete, and no source: nctab's profiles name none.
Finding sources is research (D-5.2); where a document contradicts revision 1,
as Fanuc's lathe manuals may for the distance codes, where `G90` is a turning
cycle in the G code system A and incremental moves use the addresses `U` and
`W`, the data changes in a later revision.

Revision 2 gives the codes that 0.3 read by their numbers their effects
(M-1.1): `program-end` to `M2` and `M30`; `tool-change` to `M6`, in every
built-in dialect but `fanuc-turn`, which selects tools by the `T` word; and
length compensation to `G43`, `G44` and `G49` where the dialect knows them
(`fanuc-mill`, `haas-mill`; `generic-iso` has no `G44`).

Revision 3 gives each dialect its default units and plane, which 0.3 left
unknown and took from `G17`: millimetres in all five, and the plane XY but in
`fanuc-turn`, a lathe, whose plane is ZX.

Revision 4 gives each dialect its tolerances for each unit system (M-1.5,
N-1.4), where 0.3 had one value whatever the units: in millimetres those of
revision 3, 0.002 for `R` arcs and 0.001 for `I J K` arcs, and in inches the
same with one decimal more, 0.0002 and 0.0001.

Revision 5 of `generic-iso` is the first with a source for every code. NIST
RS274NGC v3 is its primary source, as the one open document that gives each
code it lists one meaning; GOST 20999-83 confirms NIST's codes and adds codes
NIST does not have. A code is known when a source defines it and either its
effect on the state is one of D-1.4, or it changes nothing the state holds; a
code that would leave a part of the state wrong (the motion mode, the feed
mode, a position) stays unknown, so that `unknown-code` reports it. Where the
sources differ, revision 5 follows NIST. Against revision 4:

- `G73`, `G74` and `G76` are unknown: no source knows them;
- `M6` also has `spindle-stop`, and `M2` and `M30` also `coolant-off`;
- `G8`, `G9`, `G55` to `G59`, `G59.1` to `G59.3`, `G61`, `G61.1`, `G64`,
  `G96`, `G97`, `G98`, `G99`, `M10`, `M11`, `M48`, `M49`, `M58`, `M59` and
  `M60` are known, without effect;
- a block has at most four `M` words (D-1.5), as NIST RS274NGC v3 allows
  (section 3.3.5); GOST 20999-83 gives no limit.

Revision 5 of `haas-mill` takes its `M` codes from Haas's mill operator's
manual for its current control, by the same rule; its `G` codes stay those of
revision 4. Through-spindle coolant is not the coolant of the state, which
`M7`, `M8` and `M9` switch, so the codes that switch only it do not change
that coolant. Against revision 4:

- `M10` and `M11` engage and release the brake of a fourth axis, `M12` and
  `M13` that of a fifth, all four known without effect; revision 4 knew only
  `M11` and `M12`, which nctab's profile took for the tool unclamp and clamp,
  Haas's `M82` and `M86`;
- `M6`, and `M16`, which Haas gives the same meaning, change the tool and also
  stop the spindle and switch the coolant off; `M30` also switches the
  coolant off; `M2` only ends the program; `M89`, which switches
  through-spindle coolant off, also stops the spindle; `M199` ends the
  program;
- the manual's other `M` codes are known, without effect: `M21` to `M25`,
  `M29`, `M46`, `M48`, `M51` to `M55`, `M59`, `M61` to `M65`, `M69` to `M71`,
  `M73` to `M75`, `M78` to `M84`, `M86`, `M90`, `M91`, `M95`, `M96`, `M104`,
  `M105`, `M109`, `M116`, `M117`, `M130`, `M131`, `M138`, `M139`, `M158` to
  `M163`, `M180`, `M181` and `M300`;
- a block has at most one `M` word (D-1.5), as the manual says.

In revision 5, the axis words of the codes below are not a move (D-1.4), as
the sources say: in `fanuc-mill` from FANUC's operation and maintenance
handbook for the Series 0i-F (its G code list for machining centres in
chapter 3, the program formats of chapter 4, and the macro call of section
5.6.1) and from FANUC's descriptions of the Series 0i-F (section 5.18.2.1,
for `G92`), in `haas-mill` from Haas's page for each code:

- `G4`, a dwell, `G10`, which sets offsets, and `G52`, which shifts the
  coordinate systems: `no-move`; as with `G54` to `G59`, nclex does not apply
  the offsets, so the positions keep their values;
- `G65`, which calls a macro with arguments: `call`;
- `G92`, which sets the workpiece coordinate system so that the current
  position has the coordinates of its axis words, without moving:
  `set-position`.

`siemens-iso` keeps these codes as in revision 4 until a source describes
them, and `generic-iso` leaves `G10` and `G92` unknown, as before.

In revision 6 of `fanuc-mill` and `haas-mill`, the axis words of `G68`, which
rotates the coordinate system, and `G51`, which scales a figure, are not a move
either but a centre: `no-move`. In `fanuc-mill` this comes from FANUC's
descriptions of the Series 0i-F (sections 5.43 to 5.45): the centre is absolute
in incremental mode too, and without axis words it is the current position. In
`haas-mill` it comes from Haas's mill operator's manual (sections 7.1.22 and
7.1.31): without axis words the centre is the current position there too, and
of incremental mode the manual says nothing. nclex applies neither the rotation
nor the scaling, as it applies no offset, so after either, and after
`G69` or `G50` cancels it, a position is that of the coordinates the program
had until the next absolute coordinate of its axis. Revision 6 of `fanuc-mill`
also:

- knows `G54.1`, which selects an additional workpiece coordinate system
  (descriptions, section 5.21), without effect, as `G54` to `G59`;
- gives `G66`, the modal macro call, the effect `call`: its axis words are
  arguments (handbook, section 5.6.2). The control calls the macro after each
  move that follows, not on the line itself. nclex does not follow the calls
  (M-2.3); the positions are unknown from the `G66` line on, and an axis a
  later move names is where that move puts it, though the macro may move it on.

Revision 6 of `haas-mill` also, from the same manual:

- gives `G31`, a move that stops when the probe signals, the effect
  `reference-return` (section 7.1.12): its axes end where the program does not
  say;
- gives `G47`, which engraves a text, the effect `call` (section 7.1.19): its
  axis words are the start of the text and the depth, and the manual does not
  say where the tool ends;
- knows `G110` to `G129`, by which Haas also selects the additional work
  offsets `G154 P1` to `P20`, without effect, as `G154` and `G54` to `G59`
  (sections 7.1.58 and 7.1.63). nclex does not check the number of the offset
  (`P1` to `P99`).

`G12` and `G13`, which mill a circular pocket, stay without effect: their `Z`
is the depth, where the tool ends (section 7.1.7). With `G91` and a repeat
count `L` the control goes down `L` times, and nclex once (M-2.3).

`G51` of `siemens-iso` stays without effect until a source describes it. The
other codes of these functions, such as `G50.1`, `G51.1` and `G68.2`, are not
in the dialects: the axes named beside them are unknown (M-2.6), which is right
for them too, as they change the coordinates the program is written in.

In revision 5, `fanuc-turn` follows FANUC's G code system A, the system the
handbook and descriptions of the Series 0i-F give for lathes (handbook,
table 3.2; descriptions, chapter 5). Against revision 4:

- `U`, `W`, `V` and `H` are the incremental addresses of `X`, `Z`, `Y` and
  `C` (D-1.7; descriptions, table 5.10 (a)); `U`, `W` and `V` are no longer
  axes of their own: `U-2.` moves `X` by −2 in every block, and `G28 U0`
  returns `X` to the reference position;
- the lathe has no radius-offset and no length-offset word (M-1.2): the
  lowest digits of the `T` word are the offset number (descriptions,
  section 8.1), and the offset numbers `D` and `H` are of the machining
  centre only (table 5.7 (a)). Revision 4 had `D` and `H`, as nctab's
  profile has;
- `G90`, `G92` and `G94` are the cutting, threading and end face cycles of
  group 01, where revision 4 had absolute programming, no effect and feed
  per minute. Each is `cycle` and `no-move`: its axis words are the end
  point of the cut, and the tool goes back to the start point at the end of
  each line (descriptions, section 5.35, figures 5.35.1 to 5.35.3), so no
  line of the cycle changes a position (M-2.5). `G91` and `G95` are
  unknown: system A has neither;
- `G98` and `G99` set feed per minute and feed per revolution (group 05),
  and a program starts in feed per revolution (descriptions, sections 4.3 and
  4.4);
- `G70`, the finishing cycle, is `no-move`: at its end the tool goes back
  to the start point (descriptions, section 5.36.4). `G71` to `G76`, the
  other multiple repetitive cycles of group 00, are `call`: their axis words
  are depths, allowances, escapes and end points of the cycle, and the
  descriptions do not say where the tool stops (sections 5.36.1 to 5.36.3
  and 5.36.5 to 5.36.7). Revision 4 had `G73`, `G74` and `G76` as drilling
  cycles. The blocks of the finishing shape after `G71` to `G73` are read as
  moves, as nclex follows no sequence numbers;
- `G86` is unknown: the drilling cycles of system A are `G80` to `G85` and
  `G87` to `G89`;
- `G4`, `G10` and `G52` are `no-move` and `G65` is `call`, as in
  `fanuc-mill`, and `G50` is `set-position`, the coordinate system setting
  of system A (descriptions, section 5.18.2.1).

Positions on `X` are compared and measured as written: whether a lathe's `X`
is a diameter is a parameter of the control (descriptions, section 5.13),
and the documents read give no rule for the centre words of an arc on a
diameter axis.

The revisions of 0.7, revision 5 of `fanuc-mill`, `fanuc-turn`, `haas-mill`
and `siemens-iso` and revision 6 of `generic-iso`, give `I J K` arcs the
radius tolerance 0.003 in millimetres and 0.0003 in inches (N-1.4), where
revision 4 had 0.001 and 0.0001, less than rounding to 3 or 4 decimals can
make the start and end radii differ.

The revisions of 0.7 give the effects of the speed group (D-1.4) to the codes
their sources describe so. `G96` is `speed-surface` and `G97` `speed-rpm` in
`fanuc-mill` and `fanuc-turn` (FANUC's handbook, tables 3.1 and 3.2, and
descriptions, section 7.13) and in `generic-iso` (GOST 20999-83, which names
them constant cutting speed and revolutions per minute); `G92` of
`fanuc-mill` and `G50` of `fanuc-turn`, which set the coordinate system or
clamp the spindle speed, have `speed-limit` beside `set-position` (the same
tables, and the program formats of the handbook's chapter 4). `fanuc-mill`
revision 4 did not know `G96` and `G97`; the others knew them without
effect. `haas-mill` and `siemens-iso` keep theirs as they were until a source
describes them.

No built-in dialect has an effect of the axis clamp group (0.7.1). Haas's
`M10` to `M13` engage and release the brakes of the fourth and fifth axes
(the operator's manual of the mill), and `haas-mill` knows them without
effects until a source says whether the control refuses a move of an axis
whose brake is engaged or releases the brake for it.

The codes, their sources, where the sources differ and what was left out and
why are in `docs/research/code-dictionaries.md`. `Dialect::new` and
`Dialect::default` take the codes and the limit of `generic-iso`, so they
have these too. `fanuc-mill`, `fanuc-turn` and `siemens-iso` give no limit
until a source gives theirs.

**D-5.2 Sources.** `data/sources.toml` lists the documents the data comes from,
each with an identifier, title, edition or year, and where it can be obtained.
A source is a document about the controls: a standard (ISO 6983-1, GOST
20999-83), a public reference (NIST RS274NGC), or a manufacturer's manual,
named down to the control model and edition. Descriptions are written in nclex's own words; no text or table is
copied from a source. A code entry names its source as `source`, one of those
identifiers. A data file gives a limit of M codes per block (D-1.5) only with
its source, as `max_m_codes_source` after `max_m_codes`, and so a default
feed mode per revolution, incremental addresses (D-1.7) and word roles
without an address (M-1.2), as `default_feed_mode_source`,
`incremental_addresses_source` and `words_source`. A code with no
`source` comes from nctab's profiles (revision 1)
and has no document behind it yet: a debt. A test counts the codes without a
source and fails if the count grows above the number recorded in the test,
which only ever goes down, so a code that a revision adds has a source. The
research behind the data is kept in `docs/research/code-dictionaries.md`.

**D-5.3 Revisions.** Each built-in dialect has a revision, a positive integer;
the changelog of each release names the revisions it has. A release that
changes a built-in dialect, even only a description, raises its revision by
one, however many changes went into it, and lists it in the changelog under the
dialect's name and new revision; so a file based on a built-in dialect follows
at most once a release. Sources, comments and layout are not part of the
dialect (D-5.1) and change without a revision. CI compares each data file with
the last release: a file whose dialect differs from it must have the
revision of that release plus one (1 for a new dialect) and a line in the
changelog naming the dialect and that revision; a file whose dialect is equal
keeps its revision. Only the current revision of each built-in dialect exists
in a release; a file based on an older one is refused (D-4, case 5) rather than
given data it was not written for.
`Dialect::fanuc_mill()` and the other constructors always give the current
revision, and `Dialect::built_in_revision` tells which.

## 6. nctab profiles

**D-6.1 Adapter.** nctab's machine profiles have keys of their own. The module
`dialect::nctab` reads them, with the `serde` feature, into a dialect, so that
nctab can run on nclex (after 1.0). The adapter
follows nctab 0.2.1's loader: the keys are those of its profile model, `id` and
`label` are required, the other keys default as in nctab, and an unknown key is
refused, as nctab refuses it.

**D-6.2 Mapping.**

- `id` → name; a built-in name is accepted here, since nctab's own profiles
  carry them.
- `comment`, `program_delimiters`, `skip_address`, `block_number`, `axes`,
  `tool_word`, `radius_comp`, `length_comp`, `feed`, `spindle`,
  `arc_center_absolute` → the fields of D-1.1.
- `gcodes` and `mcodes` → the codes, each key read by value (`"G01"` is code
  1), the value as its description; a key whose address does not match its
  table, or that is not a code, is refused. An address whose nctab table is
  not empty has a complete table, as nctab judges only those.
- `planes`, `absolute`, `incremental` → the effects plane, `absolute` and
  `incremental` of the codes they name, which become known if the tables
  do not list them; the other effects of M-1.1 but the tool change are given
  to the codes of the M-1.1 table, as nctab reads those codes by their
  numbers whatever the profile.
- `toolchange_patterns` → the effect `tool-change` of `M6` when a pattern
  contains `M06` in any case, `M6` becoming known; otherwise no code changes
  tools (N-1.2).
- `units` → the default units, which nctab reads and does not use (M-5.6);
  the default plane is the plane `planes` gives `G17`, XY if none, as nctab
  starts in it.
- `label`, `max_block_number`, `arc_ijk`, `arc_r`, `diameter_mode`, `case`,
  `decimal_sep`, `digits` are read and not used.
- The tolerances, which nctab profiles do not have, are those of the built-in
  dialects: arc tolerance 0.002 mm and 0.0002 in (M-1.5), radius tolerance
  0.003 mm and 0.0003 in (N-1.4).
- The M codes per block, which nctab profiles do not have, have no limit
  (D-1.5), and they name no address for an implied point (D-1.6), no
  incremental address (D-1.7), no tool offset digits (D-1.8), no variable
  name (D-1.9), and feed per minute as the default feed mode, as nctab starts in it. No code has an
  effect of the speed group (D-1.4), which nctab does not have.

**D-6.3 One way.** The adapter only reads. A dialect is written in nclex's form
(D-3.5); nctab's profiles stay nctab's files.

**D-6.4 In the differential test.** The differential test reads nctab's
profiles (`tests/data/nctab-profiles/`) with the adapter and compares nclex and
nctab under those dialects, not under the built-in ones, so that the built-in
dialects may know more codes than nctab's profiles. A test of the adapter
spells out the expected dialect of each profile field by field.

## 7. Differences from nctab

**D-7.1 File form.** nclex's dialect files of format 2 are its own (D-3);
nctab's profiles are read by the adapter (D-6). In 0.3 nclex read nctab's keys
directly and ignored those it did not use; 0.4 to 0.6 read that form too, and
0.7 refuses it (D-3.6).

**D-7.2 One table of codes.** In nctab the dictionary (`gcodes`, `mcodes`) and
the codes that change the state (`planes`, `absolute`, `incremental` and the
codes built into its state walk) are separate, so a profile may warn
`unknown-code` for a code its state walk obeys (`G91` in `fanuc-turn`). In
nclex a code with an effect is known (D-1.3), and the adapter makes it known.
The differential test leaves out nctab's `unknown-code` findings for codes with
an effect in the dialect.

## 8. Conversion

**D-8.1 Converting a file.** Reading a file and writing the dialect converts
it to the complete form of format 2 (D-3.5). The example program
`convert_dialect` does it for one file: it writes the converted dialect next
to the original as `<name>.format2.toml`, never changes the original, refuses
to overwrite a file that exists, and prints both paths. A file of 0.3 is
converted with the same example of nclex 0.6, the last version that reads it.

**D-8.2 What changes.** A converted file is complete: it lists every field and
every code, including those it took from its base, so that it means the same
dialect in every later version. Converting a dialect read with
the adapter gives a file of nclex's form, not an nctab profile (D-6.3).
