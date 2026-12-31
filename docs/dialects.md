# Dialects: a guide

A dialect tells nclex how one control reads a program: which characters start
comments, which letters are axes, what each `G` and `M` code does. nclex reads
no code by its number. Everything a code does comes from the dialect, so a
control that differs from the built-in ones is described by data, never by a
change to nclex.

This guide shows how to make a dialect, from a file or in code, and how to
check it. The [dialect specification](spec/dialect.md) is the reference: every
rule below links to it. The examples in this guide are run by the tests
(`tests/guide_dialects.rs`), so they stay correct as nclex changes.

## 1. Start from a built-in dialect

nclex has five built-in dialects. Their data starts from nctab's machine
profiles, `generic-iso`'s from public documents, and is kept under revisions
([D-5](spec/dialect.md)):

| Name | Control | Plane before `G17`–`G19` |
|---|---|---|
| `fanuc-mill` | Fanuc milling | XY |
| `fanuc-turn` | Fanuc turning | ZX |
| `haas-mill` | Haas mills | XY |
| `siemens-iso` | Siemens in ISO mode (`;` comments only) | XY |
| `generic-iso` | a generic ISO 6983 control, after NIST RS274NGC and GOST 20999-83 | XY |

`fanuc-turn` follows FANUC's G code system A: `G90`, `G92` and `G94` are
turning cycles, `U`, `W` and `V` move `X`, `Z` and `Y` by amounts, and
programs start in feed per revolution. It reads `X` as written, whether the
machine programs it as a diameter or a radius.

All five start in millimetres. When your control is close to one of them,
start from it: a file based on it says only what differs (section 2). When it
is not close to any, write a complete file (section 3) or build the dialect in
code (section 5).

```rust
use nclex::dialect::Dialect;
use nclex::modal::{Plane, Units};

for name in Dialect::BUILT_IN {
    let dialect = Dialect::built_in(name).unwrap();
    assert_eq!(dialect.default_units(), Units::Millimetre);
}
assert_eq!(Dialect::fanuc_turn().default_plane(), Plane::ZX);
assert_eq!(Dialect::built_in_revision("fanuc-mill"), Some(6));
```

## 2. A file based on a built-in dialect

With the `serde` feature a dialect is read from a file in any serde format.
The examples are TOML. This file describes a machining centre with a Fanuc
control, a fourth axis, through-spindle coolant and no polar coordinates:

```toml
format = 2
name = "shop-vmc"
base = "fanuc-mill"
base_revision = 6
axes = ["X", "Y", "Z", "A"]   # the whole list: no B or C on this machine
default_units = "inch"

[add.G]
"43.4" = { description = "Tool centre point control" }

[add.M]
"88" = { effects = ["coolant-on"], description = "Through-spindle coolant on" }
"89" = { effects = ["coolant-off"], description = "Through-spindle coolant off" }

[replace.M]
"30" = { effects = ["spindle-stop", "coolant-off", "program-end"], description = "End of program" }

[remove]
G = ["15", "16"]   # polar coordinates
```

Load it with any serde format crate. Here the text is a shorter file, inline;
from disk it is `std::fs::read_to_string("shop-vmc.toml")?`:

```rust
# #[cfg(feature = "serde")] {
use nclex::dialect::Dialect;
use nclex::modal::{Effect, Units};

let text = r#"
format = 2
name = "shop-vmc"
base = "fanuc-mill"
base_revision = 6
axes = ["X", "Y", "Z", "A"]
default_units = "inch"

[add.M]
"88" = { effects = ["coolant-on"] }
"#;
let vmc: Dialect = toml::from_str(text)?;
assert_eq!(vmc.name(), "shop-vmc");
assert!(vmc.is_axis('A') && !vmc.is_axis('B'));
assert_eq!(vmc.default_units(), Units::Inch);
assert!(vmc.effects('M', 88).contains(Effect::Coolant(true)));
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

What a based file holds ([D-3.2](spec/dialect.md)):

- `format = 2`, `name`, `base` and `base_revision` are required.
- Any key of section 4 may be given, and replaces the base's value whole:
  `axes` is the whole list, and `[words]`, if given, names all five
  addresses. Each tolerance key is a value of its own.
- `[add.G]`, `[add.M]` add codes the base does not know; `[replace.G]`,
  `[replace.M]` replace the whole entry of a code it knows, effects and
  description together; `[remove]` lists codes it knows that your control does
  not. A based file has no `[codes]`.

**`base_revision`** is the revision of the built-in dialect the file was
written against. When a release of nclex changes that dialect, it raises the
revision by one, and your file is refused with a message that names both
revisions.
Nothing changes under you without notice. Read what changed in the
[changelog](../CHANGELOG.md), under the dialect's name and new revision, then
either update `base_revision` or freeze the dialect (section 3).

```toml
# refused: base_revision
format = 2
name = "shop-vmc"
base = "fanuc-mill"
base_revision = 1
```

## 3. A complete file

A complete file gives every key and every code. It depends on no built-in
data, so it means the same dialect in every later version of nclex. Here is a
router whose control knows only `( )` comments and the codes it needs for its
effects:

```toml
format = 2
name = "shop-router"
comment = ["()"]
program_delimiters = ["%"]
block_skip = "/"
block_number = "N"
axes = ["X", "Y", "Z"]
arc_centres = "incremental"
arc_tolerance_mm = "0.002"
arc_tolerance_inch = "0.0002"
radius_tolerance_mm = "0.003"
radius_tolerance_inch = "0.0003"
default_units = "mm"
default_plane = "xy"
complete_codes = []   # the tables list only the codes with effects

[words]
tool = "T"
radius_offset = "D"
length_offset = "H"
feed = "F"
speed = "S"

[codes.G]
"0" = { effects = ["rapid"], description = "Rapid positioning" }
"1" = { effects = ["linear"] }
"2" = { effects = ["arc-cw"] }
"3" = { effects = ["arc-ccw"] }
"17" = { effects = ["plane-xy"] }
"20" = { effects = ["inch"] }
"21" = { effects = ["mm"] }
"90" = { effects = ["absolute"] }
"91" = { effects = ["incremental"] }

[codes.M]
"3" = { effects = ["spindle-cw"] }
"5" = { effects = ["spindle-stop"] }
"6" = { effects = ["tool-change"] }
"30" = { effects = ["spindle-stop", "program-end"] }
```

You rarely write one by hand. nclex always writes a dialect in the complete
form, keys in a fixed order ([D-3.5](spec/dialect.md)), so the easy way to get
one is to load a based file and write it back. This is also how a dialect is
frozen against changes to its base:

```rust
# #[cfg(feature = "serde")] {
use nclex::dialect::Dialect;

let based = "format = 2\nname = \"shop-vmc\"\nbase = \"fanuc-mill\"\nbase_revision = 6\n";
let vmc: Dialect = toml::from_str(based)?;
let complete = toml::to_string(&vmc)?;
assert!(complete.starts_with("format = 2\nname = \"shop-vmc\"\n"));
assert!(!complete.contains("base"));
// It reads back as the same dialect.
assert_eq!(toml::from_str::<Dialect>(&complete)?, vmc);
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

A built-in dialect cannot be written back under its own name: a file cannot
take the name of a built-in dialect ([D-1.2](spec/dialect.md)). Base a file on
it under a name of your own, as above.

## 4. The keys

| Key | Values | Meaning | Rule |
|---|---|---|---|
| `name` | 1 to 64 characters from `a–z`, `0–9`, `-`, starting with a letter; not a built-in name | Names the dialect, in messages such as `unknown-code` | [D-1.2](spec/dialect.md) |
| `comment` | `[";"]`, `["()"]` or both | `;` to the end of the line, `( … )` | [L-3](spec/lexical.md) |
| `program_delimiters` | a list of single characters | Characters that start and end a program, such as `%` | L-3 |
| `block_skip` | one character, or `""` for none | The block-skip mark, such as `/` | L-3 |
| `block_number` | one letter | The address of block numbers, such as `N` | L-3 |
| `axes` | a list of letters | The addresses of axis words | L-3 |
| `arc_centres` | `"incremental"` or `"absolute"` | `I J K` as offsets from the start point, or as a point | [M-1.3](spec/state.md) |
| `arc_tolerance_mm`, `arc_tolerance_inch` | a decimal string of at least 0 | How far the half chord of an `R` arc may exceed `\|R\|`, in a line in those units | M-1.5 |
| `radius_tolerance_mm`, `radius_tolerance_inch` | a decimal string of at least 0 | How far the end radius of an `I J K` arc may differ from its start radius, in a line in those units | [N-1.4](spec/lint.md) |
| `default_units` | `"mm"` or `"inch"` | The units of the lines before the first `G20` or `G21` | M-2.2 |
| `default_plane` | `"xy"`, `"zx"` or `"yz"` | The plane of the lines before the first plane code | M-2.2 |
| `complete_codes` | `[]`, `["G"]`, `["M"]` or `["G", "M"]` | The addresses whose tables list every code the control knows | [D-1.3](spec/dialect.md) |
| `max_m_codes` | an integer from 0 to 255; may be left out | The most `M` words a block may have; 0 or none for no limit | [D-1.5](spec/dialect.md) |
| `implied_point` | a list of letters other than `G` and `M`; may be left out | The addresses on which a number without a decimal point is read in the control's least input increment | [D-1.6](spec/dialect.md) |
| `incremental_addresses` | a table from axes to letters, such as `{ X = "U", Z = "W" }`; may be left out | The address whose words move each axis by their value in either distance mode | [D-1.7](spec/dialect.md) |
| `default_feed_mode` | `"per-minute"` or `"per-revolution"`; may be left out, for per minute | The feed mode of the lines before the first feed mode code | M-2.2 |
| `tool_offset_digits` | an integer from 1 to 3; may be left out, for none | How many of the lowest digits of a tool word are the offset number, as the machine is set | [D-1.8](spec/dialect.md) |
| `variable_names` | a list of names, such as `["_OFSX"]`; may be left out, for none | The names a macro variable may have without brackets, `#_OFSX` | [D-1.9](spec/dialect.md) |
| `[words]` | `tool`, `radius_offset`, `length_offset`, `feed`, `speed`: one letter each, or `""` for none | The addresses of the tool, offset, feed and speed words; `""` when the control has no such word | M-1.2 |
| `[codes.G]`, `[codes.M]` | code entries | The codes the control knows (section 6) | D-1.3 |

Tolerances are strings (`"0.002"`, not `0.002`) so that they are read exactly
as written. The built-in dialects have 0.002 and 0.003 in millimetres, and
0.0002 and 0.0003 in inches, as inch programs are written with one decimal
more: they cover end points and centres rounded to 3 decimals in millimetres
and to 4 in inches.

Letters and characters must not clash ([D-2.1](spec/dialect.md)). The axes,
the block address, the five word addresses and the letters whose meaning is
fixed (`G`, `M`, `O`, `I`, `J`, `K`, `R`) are pairwise different. The block
skip, the program delimiters and the comment characters are pairwise
different, and none is a letter or a digit.

## 5. A dialect in code

The same dialect can be built in code. `Dialect::new` starts from the fields
and codes of `generic-iso`, and each builder checks the dialect. A builder
that would break a rule returns an error and leaves the dialect unchanged.

```rust
use nclex::dialect::{Code, Dialect, WordRole};
use nclex::modal::{Effect, Plane, Units};

let lathe = Dialect::new("shop-lathe")?
    .with_axes(['X', 'Z', 'C'])?
    .with_default_plane(Plane::ZX)
    .with_default_units(Units::Inch)
    .with_arc_tolerance(Units::Inch, "0.0005".parse()?)?
    .with_code(
        'M',
        "88".parse()?,
        Code::new()
            .with_effect(Effect::Coolant(true))?
            .with_description("Through-spindle coolant on")?,
    )?
    .with_complete_table('M', false)?;
assert!(lathe.is_axis('C') && !lathe.is_axis('Y'));
assert!(lathe.effects('M', 88).contains(Effect::Coolant(true)));

// A letter changes roles in two steps, through a letter that has none:
// here `T` becomes an axis and the tool address moves to `Q`.
let lathe = lathe
    .with_address(WordRole::Tool, 'Q')?
    .with_axes(['X', 'Z', 'C', 'T'])?;
assert_eq!(lathe.address(WordRole::Tool), Some('Q'));
assert!(Dialect::new("shop")?.with_axes(['X', 'T']).is_err());

// A role the control has no word for has no address, which frees its
// letter: here `H` moves `C` by an amount, as on a Fanuc lathe.
let lathe = lathe
    .with_address(WordRole::LengthOffset, None)?
    .with_incremental_addresses([('X', 'U'), ('C', 'H')])?;
assert_eq!(lathe.incremental_axis('H'), Some('C'));
# Ok::<(), Box<dyn std::error::Error>>(())
```

## 6. Codes and effects

A code is a key in `[codes.G]` or `[codes.M]` (or `[add.…]`, `[replace.…]`),
written as its value without the address, in its shortest form: `"0"`, `"1"`,
`"54.1"`, never `"01"`, `"G1"` or `"54.10"` ([D-3.3](spec/dialect.md)). In
TOML a key with a point must be quoted. An unquoted `54.1` is a table `54`
holding `1`, and nclex refuses it with a message that shows the quoted key.

Each entry has `effects`, a list that may be empty, and an optional
`description` of 1 to 80 characters; a code that clamps or unclamps axes also
has `clamp_axes` (below). `{}` is a code the control knows that changes no
state. A code with a fraction has effects like any other, from 0.7.4:
`"51.1" = { effects = ["no-move"] }`. Only `cycle` needs a whole code, from 0
to 65535.

The effects ([D-1.4](spec/dialect.md)):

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
| axis clamp | `axis-clamp`, `axis-unclamp` (from 0.7.1) |

A code has at most one effect of each group. `M30` may stop the spindle, turn
the coolant off and end the program. No code may both start and stop the
spindle. `tool-change` and `program-end` change no state, but lint reads them.
A `T` word followed by a move with no `tool-change` code in between gets the
info `tool-not-changed` ([N-4.7](spec/lint.md)), and a program with no
`program-end` code gets `missing-program-end` (N-4.8). A dialect with no code
of `tool-change`, such as `fanuc-turn`, which selects tools by the `T` word
alone, gets no `tool-not-changed`.

**Axis words that are not a move.** A code of the axis-words group decides
what the axis words of its block are ([M-2.6](spec/state.md)). Give
`no-move` to a code whose axis words are arguments or settings, such as a
dwell `G4 X2.` or offset data `G10 L2 P1 X100.`: no axis moves. Give `call`
to a macro or subprogram call whose arguments may include axis letters, such
as `G65 P9810 X10. Y20.`: no axis moves for them, and every position is
unknown after the block, as the macro may move the tool. The macro's other
arguments are read as ordinary words, which is a known limit: `G65 P9010 F300
T5` makes the feed 300 and the tool 5 for nclex, though the control only
passes 300 and 5 to the macro, and lint may then warn about a tool or a speed
that the program does not set there. The next move from
an unknown position is not measured. Give `set-position` to a code that gives
the current position new coordinates without moving, such as `G92 X0 Y0`.
A line with any of these three is not a motion line, so lint and the path
lengths leave it out. Give `reference-return` to a move that ends where the
program does not say, as `G28` does, or a probing move such as `G31 Z-1.`,
which stops at the part: its line is a motion line, and the axes it names are
unknown after it. A canned cycle may have one of them too: every line of
the cycle then reads its axis words so, as a lathe's turning cycle `G90`,
which is `cycle` and `no-move` in `fanuc-turn`, ends each pass where it
started. Give `call` to a cycle that ends where its documents do not say.

**A code without effects says that its axis words are a move.** Add a code as
`{}` only when that is so. nclex then moves the axes to `X0 Y0` in `G100 X0 Y0`
and gives no warning, so a code added only to silence `unknown-code` can put
the tool where it is not, and lint then judges the next arc from there. Look
the code up first, and give it the effect of the table above that says what
its axis words are; `call`, after which every position is unknown, is the safe
choice when its documents do not say. While a dialect does not know a `G` code,
nclex does not guess (from 0.7.4): the axes named beside it are unknown until
the next absolute move ([M-2.6](spec/state.md)).

**Rotation and scaling are not applied.** `G68` and `G51` of `fanuc-mill` and
`haas-mill` are `no-move`: their axis words are the centre. nclex follows the
coordinates as the program writes them and does not turn or scale them. After
`G68 X0 Y0 R45.`, and again after `G69`, the tool has other coordinates than
before, and nclex keeps the old ones until the next absolute coordinate of the
axis. Programs that go on with an absolute move, as posts write them, are
followed exactly; an incremental move or an arc straight after the line is
measured from a point that may be wrong. To have no position there, give the
code `call` in a file of your own (`[replace.G]`): every position is then
unknown until the next absolute move.

**Calls and jumps are not followed.** nclex walks the lines in the order of
the text ([M-2.3](spec/state.md)). It does not jump to a subprogram for `M98`
or back for `M99`, and does not repeat blocks; a subprogram in the same text
is walked where it is written. A lathe's `G71` to `G73` take their passes
from a contour written after them: the contour is walked once, and the passes
are not counted, so the path length is a lower bound there.

**A lathe's `T` word.** On a Fanuc lathe `T0303` selects tool 3 and offset 3
in one word: how many of the lowest digits are the offset, one to three, is a
parameter of the machine. Give it as `tool_offset_digits` in a file based on
`fanuc-turn` ([D-1.8](spec/dialect.md)): with `tool_offset_digits = 2` the
state has tool 3 and offsets 3, the statistics list tool 3, and `T0303` then
`T0304` is one tool change. Without the key nclex keeps the whole value, 303,
as the tool.

**Macro variables with a name.** In brackets a name is read in every dialect,
and there is nothing to configure: `X[#_OFSX]`, `[#_ALM]=100`. A program may
also write the name without brackets, `#_OFSX=1.` or `X#_OFSX`. Nothing in the text
says where such a name ends: `X#_OFSXY5.` is `X#_OFSX` and `Y5.` only for a
control that knows `_OFSX`. So nclex does not guess: it reports the `#` as
`bad-macro` until the dialect gives the name ([D-1.9](spec/dialect.md)):

```toml
format = 2
name = "shop-named"
base = "fanuc-mill"
base_revision = 6
variable_names = ["_OFSX", "_OFSY", "_OFSZ"]
```

Give only names that your control reads without brackets, and all of them: of
two names that match, the longer is taken, so with `_OFS` alone `#_OFSX` is
the variable `_OFS` and an `X`. Names are the same in either case. nclex does
not evaluate variables: a position, a feed or a tool given by one is unknown.

**What the `S` word is.** `G96` makes `S` a surface speed that the control
keeps by changing the spindle speed, `G97` makes it the spindle speed in
revolutions per minute, and on a Fanuc lathe `G50 S3000` sets the highest
spindle speed instead ([M-2.5](spec/state.md)). Give such codes
`speed-surface`, `speed-rpm` and `speed-limit`: the state then keeps the speed
mode and the speed limit apart from the speed, `speed-without-spindle` says
nothing on `G50 S3000`, and the motion statistics count the lines in each
speed mode, so a range of `S` values that mixes the two shows.

**Axis clamps.** Many machines hold a tilting table or a rotary axis with a
brake that the program engages and releases with `M` codes the machine's
builder chooses, such as `M10` and `M11`. Give such codes `axis-clamp` and
`axis-unclamp` with the axes they act on in `clamp_axes`
([D-1.3, D-1.4](spec/dialect.md)):

```toml
format = 2
name = "shop-5axis"
base = "fanuc-mill"
base_revision = 6

[add.M]
"10" = { effects = ["axis-clamp"], clamp_axes = ["B"], description = "B-axis clamp" }
"11" = { effects = ["axis-unclamp"], clamp_axes = ["B"], description = "B-axis unclamp" }
```

The state then keeps each axis clamped, unclamped or unknown
([M-2.9](spec/state.md)): unknown at the start, as nclex cannot know whether
the brake was engaged before the program, and after a macro call. Lint warns
`clamped-axis-moves` when a motion line moves an axis that is clamped
([N-7.6](spec/lint.md)): `B moves while clamped; M11 unclamps it`. A move is a
change of position, so a post-processor that writes `B45.` on every line
moves nothing while `B` stays at 45; a line that clamps or unclamps and moves
is not judged, as the machine's builder decides whether its `M` code runs
before or after the move. Give the effects only when your program releases
the brake itself: on a control that releases it for a move by itself, keep
the codes known without effects (`"10" = { description = "B-axis clamp" }`).
No built-in dialect clamps.

```rust
# #[cfg(feature = "lint")] {
use nclex::dialect::{Code, Dialect};
use nclex::lint::lint;
use nclex::modal::Effect;
use nclex::program::Program;

let clamp = |on| Code::new().with_effect(Effect::AxisClamp(on))?.with_clamp_axes(['B']);
let shop = Dialect::fanuc_mill()
    .with_code('M', "10".parse()?, clamp(true)?)?
    .with_code('M', "11".parse()?, clamp(false)?)?;
let program = Program::new("%\nO1\nG0 B0\nM10\nG0 B45.\nM30\n%\n", shop)?;
let moves: Vec<_> = lint(&program)
    .diagnostics()
    .iter()
    .filter(|d| d.code() == "clamped-axis-moves")
    .map(|d| d.message().to_owned())
    .collect();
assert_eq!(moves, ["B moves while clamped; M11 unclamps it"]);
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

**Axes other than `X`, `Y` and `Z`.** A line in which a rotary axis or an
axis beside `X`, `Y` or `Z` moves is not measured, with the reason *axis*
([M-4.2](spec/state.md)): its share of the path depends on the machine. Its
positions are kept as written.

**Text that is not NC code.** Some CAM systems can mark each line of their
output with where it came from, for example a prefix `[L0067, B000020]` that
names a line of the post-processor and a block of the toolpath. nclex reads
such a prefix as the control would: its characters are `unexpected-char`
warnings and its `B000020` is a word, here a move of the `B` axis that the
program does not make. Remove the prefix before lexing and keep it beside the
line: the program keeps one line per line, so a diagnostic's line number
finds its tag.

```rust
use nclex::dialect::Dialect;
use nclex::program::Program;

let traced = "[L0067, B000020] G0 X15. Y36.473\n[L0085, B000100] G1 Z-1. F300\n";
// "[tag] block" gives the tag and the block; a line without a tag is kept.
let (tags, blocks): (Vec<Option<&str>>, Vec<&str>) = traced
    .lines()
    .map(|line| {
        line.strip_prefix('[')
            .and_then(|rest| rest.split_once("] "))
            .map_or((None, line), |(tag, block)| (Some(tag), block))
    })
    .unzip();
let program = Program::new(blocks.join("\n"), Dialect::fanuc_mill())?;
assert_eq!(program.lines().count(), tags.len());
assert_eq!(tags[1], Some("L0085, B000100"));
# Ok::<(), Box<dyn std::error::Error>>(())
```

**Complete tables.** `complete_codes` names the addresses whose table lists
every code the control knows. For those addresses lint warns `unknown-code`
on any other code ([N-3.3](spec/lint.md)). Leave an address out when its table
lists only the codes you need for their effects, so that every other code is
not a warning. The router above does that for both addresses. Do not leave `G`
out only to have fewer warnings: nclex then takes the axis words beside a code
it does not know as a move, as it cannot tell such a code from one you left
out, and says nothing.

**M codes per block.** `max_m_codes` is the most `M` words your control
accepts in one block; lint reports a block with more as the error
`too-many-m-codes` ([N-7.4](spec/lint.md)). Give it only when you know your
control's limit. Left out, or 0, there is no limit. `generic-iso`, and so
`Dialect::new`, allows four, as NIST RS274NGC does; `haas-mill` allows one,
as Haas's mill operator's manual does; the other built-in dialects give none.

**Implied point.** On many controls a number without a decimal point is read
in the least input increment: with an increment of 0.001 mm, `X10` is
0.010 mm and `X10.` is 10 mm. List in `implied_point` the addresses on which
your control's manual says it does this, and lint warns `number-without-point`
on each such number other than zero ([N-7.5](spec/lint.md)). Left out, no
address is judged. No built-in dialect lists any, as no source gives their
controls' addresses.

**Incremental addresses.** A lathe in FANUC's G code system A has no `G90`
and `G91`: it writes `X` and `Z` for coordinates and `U` and `W` for moves
of `X` and `Z` by an amount. Give such a control
`incremental_addresses = { X = "U", Z = "W" }`: `U-2.` then moves `X` by −2
whatever the distance mode, and `G28 U0` returns `X` to the reference position
([D-1.7](spec/dialect.md)). An incremental address cannot also be an axis.
`fanuc-turn` has `U`, `W`, `V` and `H` for `X`, `Z`, `Y` and `C`, and
starts in feed per revolution (`default_feed_mode = "per-revolution"`), as
FANUC's lathes do.

**Words a control does not have.** Every key of `[words]` is given; `""`
says the control has no such word. A Fanuc lathe has no offset words: the
`T` word holds the tool and the offset number (`T0303`), so `fanuc-turn` has
`radius_offset = ""` and `length_offset = ""`, and its `D` and `H` are free
for other uses. The lint rules about a role without an address are done
([N-4](spec/lint.md)): no `comp-without-offset` on a lathe's `G41`.

## 7. Check the dialect on a program

Run a program you know through the state walk and lint (features `state` and
`lint`), and look at what changes:

```rust
# #[cfg(feature = "lint")] {
use nclex::dialect::{Code, Dialect};
use nclex::lint::lint;
use nclex::modal::Effect;
use nclex::program::Program;
use nclex::state::states;

let source = "%\nO1\nT1 M6\nS1000 M3\nM88\nG0 X0 Y0\nG5 X1\nM30\n%\n";

// fanuc-mill does not know M88 or G5.
let program = Program::new(source, Dialect::fanuc_mill())?;
let unknown: Vec<_> = lint(&program)
    .diagnostics()
    .iter()
    .filter(|d| d.code() == "unknown-code")
    .map(|d| d.message().to_owned())
    .collect();
assert_eq!(unknown, ["M88 is not in profile fanuc-mill", "G5 is not in profile fanuc-mill"]);

// In the shop's dialect M88 turns the coolant on.
let coolant = Code::new().with_effect(Effect::Coolant(true))?;
let shop = Dialect::fanuc_mill().with_code('M', "88".parse()?, coolant)?;
let program = Program::new(source, shop)?;
let coolant_on: Vec<_> = states(&program).map(|(_, state)| state.coolant()).collect();
assert_eq!(coolant_on[3..6], [false, true, true]);
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

A file that breaks a rule is refused, never repaired. The message names the
key or code and, where there is one, the fix ([D-4](spec/dialect.md)): a
missing key, a key of the other form, a code key not in its shortest form, two
effects of one group, a letter with two roles, a tolerance written as a number.

```toml
# refused: arc_tolerance_mm
format = 2
name = "shop-vmc"
base = "fanuc-mill"
base_revision = 6
arc_tolerance_mm = 0.002   # a number, not a string
```

## 8. Older files and nctab's profiles

**Files without `format`** are refused ([D-3.6](spec/dialect.md)). A file
of nclex 0.3 is converted once with the example program of nclex 0.6, the
last version that reads it; it writes the dialect in format 2 next to the
original and never changes the original:

```bash
git clone --branch v0.6.0 https://github.com/0ndrec/nclex
cd nclex
cargo run --example convert_dialect --features serde -- /path/to/shop.toml
# writes /path/to/shop.format2.toml
```

The same example of this version writes a file based on a built-in dialect
in the complete form, which freezes it ([D-8](spec/dialect.md)).

**nctab's machine profiles** are read by the adapter `dialect::nctab::Profile`
([D-6](spec/dialect.md)), as nctab reads them:

```rust
# #[cfg(feature = "serde")] {
use nclex::dialect::nctab::Profile;

let profile: Profile = toml::from_str("id = \"router\"\nlabel = \"Router\"\nunits = \"inch\"")?;
assert_eq!(profile.label(), "Router");
let dialect = profile.into_dialect();
assert_eq!(dialect.name(), "router");
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

## 9. Checklist

1. Start from the closest built-in dialect, or from a complete file if none is
   close.
2. Set the axes, the comment forms and the word addresses your control uses.
3. Set `default_units`, `default_plane` and `default_feed_mode` to what the
   control assumes before a program sets them, and `incremental_addresses`
   if it moves axes by amounts through addresses of their own.
4. Add, replace or remove codes from the control's manual. Give each code
   that changes the state its effects, `tool-change` and `program-end` to
   the codes that change tools and end programs, and `axis-clamp` and
   `axis-unclamp` with their `clamp_axes` to the codes of brakes the program
   engages and releases itself.
5. Decide which tables are complete.
6. Run a few known programs through the state walk and lint (section 7).
7. Keep the file under version control. When nclex refuses its
   `base_revision`, read the changelog, then update the revision or freeze
   the dialect.
