//! Dialect files of format 2 (dialect specification, sections 3 and 4).
#![cfg(feature = "serde")]

use nclex::dialect::{Code, Dialect, WordRole};
use nclex::modal::{Effect, Motion, Plane, Spindle, Units};
use nclex::number::Decimal;
use serde_json::Value;

fn load(text: &str) -> Result<Dialect, toml::de::Error> {
    toml::from_str(text)
}

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// The message of the error that refuses `text`.
fn refused(text: &str) -> String {
    match load(text) {
        Ok(dialect) => panic!("{text}\nwas read as {dialect:?}"),
        Err(error) => error.message().to_owned(),
    }
}

/// `text` is refused with a message that holds every one of `needles`.
fn assert_refused(text: &str, needles: &[&str]) {
    let message = refused(text);
    for needle in needles {
        assert!(
            message.contains(needle),
            "{text}\nrefused with {message:?}, which does not say {needle:?}"
        );
    }
}

/// `text` without the lines that start with `prefix`.
fn without_lines(text: &str, prefix: &str) -> String {
    let lines: Vec<_> = text
        .lines()
        .filter(|line| !line.starts_with(prefix))
        .collect();
    lines.join("\n") + "\n"
}

/// The dialect as JSON, whose keys come in the order written.
fn json(dialect: &Dialect) -> String {
    serde_json::to_string(dialect).unwrap()
}

/// The dialect as a JSON value, to compare without regard to key order.
fn value(dialect: &Dialect) -> Value {
    serde_json::to_value(dialect).unwrap()
}

/// A dialect of the values of `generic-iso` without codes, complete tables or
/// a limit of M codes, in the plane ZX of the files here.
fn bare(name: &'static str) -> Dialect {
    let dialect = Dialect::new(name)
        .unwrap()
        .with_max_m_codes(None)
        .with_complete_table('G', false)
        .unwrap()
        .with_complete_table('M', false)
        .unwrap();
    let codes: Vec<_> = dialect.codes().map(|(a, c, _)| (a, c)).collect();
    codes
        .into_iter()
        .fold(dialect, |dialect, (address, code)| {
            dialect.without_code(address, code).unwrap()
        })
        .with_default_plane(Plane::ZX)
}

/// A complete file of D-3.1 with `rest` in place of its last lines.
fn complete(rest: &str) -> String {
    format!(
        r#"format = 2
name = "shop-lathe"
comment = [";", "()"]
program_delimiters = ["%"]
block_skip = "/"
block_number = "N"
axes = ["X", "Z", "C"]
arc_centres = "incremental"
arc_tolerance_mm = "0.002"
arc_tolerance_inch = "0.0002"
radius_tolerance_mm = "0.003"
radius_tolerance_inch = "0.0003"
default_units = "mm"
default_plane = "zx"
complete_codes = []
{rest}"#
    )
}

const WORDS: &str = r#"
[words]
tool = "T"
radius_offset = "D"
length_offset = "H"
feed = "F"
speed = "S"
"#;

/// A complete file whose code tables are empty, with `extra` after the
/// common keys (a key given twice in TOML is an error of the format).
fn minimal(extra: &str) -> String {
    complete(&format!("{extra}\n{WORDS}\n[codes]\nG = {{}}\nM = {{}}\n"))
}

/// The example of D-3.1.
fn shop_lathe() -> String {
    complete(&format!(
        r#"{WORDS}
[codes.G]
"0"  = {{ effects = ["rapid"], description = "Rapid positioning" }}
"1"  = {{ effects = ["linear"] }}
"10" = {{}}
"2" = {{ effects = ["arc-cw"] }}
"4"  = {{ description = "Dwell" }}
"54.1" = {{}}

[codes.M]
"30" = {{ effects = ["coolant-off", "spindle-stop"], description = "End of program" }}
"#
    ))
}

// D-3.1: the complete form.

#[test]
fn a_complete_file_states_every_field() {
    let code = |effects: &[Effect], description: Option<&'static str>| {
        let mut code = Code::new();
        for &effect in effects {
            code = code.with_effect(effect).unwrap();
        }
        match description {
            Some(text) => code.with_description(text).unwrap(),
            None => code,
        }
    };
    let expected = bare("shop-lathe")
        .with_axes(['X', 'Z', 'C'])
        .and_then(|d| {
            d.with_code(
                'G',
                dec("0"),
                code(&[Effect::Motion(Motion::Rapid)], Some("Rapid positioning")),
            )
        })
        .and_then(|d| d.with_code('G', dec("1"), code(&[Effect::Motion(Motion::Linear)], None)))
        .and_then(|d| {
            d.with_code(
                'G',
                dec("2"),
                code(&[Effect::Motion(Motion::ArcClockwise)], None),
            )
        })
        .and_then(|d| d.with_code('G', dec("4"), code(&[], Some("Dwell"))))
        .and_then(|d| d.with_code('G', dec("10"), Code::new()))
        .and_then(|d| d.with_code('G', dec("54.1"), Code::new()))
        .and_then(|d| {
            d.with_code(
                'M',
                dec("30"),
                code(
                    &[Effect::Spindle(Spindle::Stopped), Effect::Coolant(false)],
                    Some("End of program"),
                ),
            )
        })
        .unwrap();
    assert_eq!(load(&shop_lathe()).unwrap(), expected);
}

#[test]
fn every_field_of_the_complete_form_is_read() {
    let text = complete(
        r#"
[words]
tool = "Q"
radius_offset = "E"
length_offset = "L"
feed = "f"
speed = "P"

[codes]
G = {}
M = { "6" = { effects = ["tool-change"] } }
"#,
    )
    .replace(r#"comment = [";", "()"]"#, r#"comment = ["()"]"#)
    .replace(r#"["%"]"#, r#"["%", "$"]"#)
    .replace(r#"block_skip = "/""#, r#"block_skip = """#)
    .replace(r#"block_number = "N""#, r#"block_number = "n""#)
    .replace(r#""incremental""#, r#""absolute""#)
    .replace(
        r#"arc_tolerance_mm = "0.002""#,
        r#"arc_tolerance_mm = "0.01""#,
    )
    .replace(
        r#"arc_tolerance_inch = "0.0002""#,
        r#"arc_tolerance_inch = "0.003""#,
    )
    .replace(
        r#"radius_tolerance_mm = "0.003""#,
        r#"radius_tolerance_mm = "0.0005""#,
    )
    .replace(
        r#"radius_tolerance_inch = "0.0003""#,
        r#"radius_tolerance_inch = "0.00002""#,
    )
    .replace(r#"default_units = "mm""#, r#"default_units = "inch""#)
    .replace(r#"default_plane = "zx""#, r#"default_plane = "yz""#)
    .replace("complete_codes = []", r#"complete_codes = ["M"]"#);
    let expected = bare("shop-lathe")
        .with_axes(['X', 'Z', 'C'])
        .and_then(|d| {
            let change = Code::new().with_effect(Effect::ToolChange)?;
            d.with_code('M', dec("6"), change)
        })
        .and_then(|d| d.with_complete_table('M', true))
        .and_then(|d| d.with_skip_mark(None))
        .and_then(|d| d.with_program_delimiters(['%', '$']))
        .and_then(|d| d.with_block_address('N'))
        .and_then(|d| d.with_address(WordRole::Tool, 'Q'))
        .and_then(|d| d.with_address(WordRole::RadiusOffset, 'E'))
        .and_then(|d| d.with_address(WordRole::LengthOffset, 'L'))
        .and_then(|d| d.with_address(WordRole::Speed, 'P'))
        .and_then(|d| d.with_arc_tolerance(Units::Millimetre, dec("0.01")))
        .and_then(|d| d.with_arc_tolerance(Units::Inch, dec("0.003")))
        .and_then(|d| d.with_radius_tolerance(Units::Millimetre, dec("0.0005")))
        .and_then(|d| d.with_radius_tolerance(Units::Inch, dec("0.00002")))
        .unwrap()
        .with_semicolon_comments(false)
        .with_absolute_arc_centres(true)
        .with_default_units(Units::Inch)
        .with_default_plane(Plane::YZ);
    assert_eq!(load(&text).unwrap(), expected);
}

#[test]
fn fields_are_checked_together_not_against_defaults() {
    // `T` is an axis here and the tool address is `Q`: no letter has two
    // roles in the file, whatever generic-iso uses `T` for.
    let text = complete(&format!(
        "{}\n[codes]\nG = {{}}\nM = {{}}\n",
        WORDS.replace(r#"tool = "T""#, r#"tool = "Q""#)
    ))
    .replace(r#"["X", "Z", "C"]"#, r#"["X", "Z", "T"]"#)
    .replace(
        r#"program_delimiters = ["%"]"#,
        r#"program_delimiters = ["/"]"#,
    )
    .replace(r#"block_skip = "/""#, r#"block_skip = "%""#);
    let dialect = load(&text).unwrap();
    assert!(dialect.is_axis('T'));
    assert_eq!(dialect.address(WordRole::Tool), Some('Q'));
    assert_eq!(dialect.skip_mark(), Some('%'));
    assert!(dialect.is_program_delimiter('/'));
}

#[test]
fn files_are_read_from_any_serde_format() {
    let dialect = load(&shop_lathe()).unwrap();
    let again: Dialect = serde_json::from_str(&json(&dialect)).unwrap();
    assert_eq!(again, dialect);
}

// D-3.5: writing.

#[test]
fn a_dialect_is_written_in_the_complete_form_in_a_fixed_order() {
    let dialect = load(&shop_lathe()).unwrap();
    assert_eq!(
        json(&dialect),
        concat!(
            r#"{"format":2,"name":"shop-lathe","comment":[";","()"],"#,
            r#""program_delimiters":["%"],"block_skip":"/","block_number":"N","#,
            r#""axes":["X","Z","C"],"arc_centres":"incremental","#,
            r#""arc_tolerance_mm":"0.002","arc_tolerance_inch":"0.0002","#,
            r#""radius_tolerance_mm":"0.003","radius_tolerance_inch":"0.0003","#,
            r#""default_units":"mm","default_plane":"zx","#,
            r#""complete_codes":[],"#,
            r#""words":{"tool":"T","radius_offset":"D","length_offset":"H","feed":"F","speed":"S"},"#,
            r#""codes":{"G":{"0":{"effects":["rapid"],"description":"Rapid positioning"},"#,
            r#""1":{"effects":["linear"]},"2":{"effects":["arc-cw"]},"4":{"description":"Dwell"},"#,
            r#""10":{},"54.1":{}},"#,
            r#""M":{"30":{"effects":["spindle-stop","coolant-off"],"description":"End of program"}}}}"#,
        )
    );
}

#[test]
fn every_effect_is_written_with_its_name() {
    let names = [
        ("0", "rapid"),
        ("1", "linear"),
        ("2", "arc-cw"),
        ("3", "arc-ccw"),
        ("81", "cycle"),
        ("80", "cancel-cycle"),
        ("17", "plane-xy"),
        ("18", "plane-zx"),
        ("19", "plane-yz"),
        ("90", "absolute"),
        ("91", "incremental"),
        ("40", "comp-off"),
        ("41", "comp-left"),
        ("42", "comp-right"),
        ("20", "inch"),
        ("21", "mm"),
        ("94", "feed-per-minute"),
        ("95", "feed-per-revolution"),
        ("28", "reference-return"),
        ("4", "no-move"),
        ("65", "call"),
        ("92", "set-position"),
        ("49", "length-comp-off"),
        ("43", "length-comp-positive"),
        ("44", "length-comp-negative"),
    ];
    let m_names = [
        ("3", "spindle-cw"),
        ("4", "spindle-ccw"),
        ("5", "spindle-stop"),
        ("8", "coolant-on"),
        ("9", "coolant-off"),
        ("6", "tool-change"),
        ("30", "program-end"),
    ];
    let table = |names: &[(&str, &str)]| {
        names
            .iter()
            .map(|(code, name)| format!("\"{code}\" = {{ effects = [\"{name}\"] }}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let text = complete(&format!(
        "{WORDS}\n[codes.G]\n{}\n[codes.M]\n{}",
        table(&names),
        table(&m_names)
    ));
    let dialect = load(&text).unwrap();
    assert_eq!(
        dialect.effects('G', 81).iter().collect::<Vec<_>>(),
        [Effect::Motion(Motion::Cycle(81))]
    );
    let written = value(&dialect);
    for (address, names) in [("G", &names[..]), ("M", &m_names[..])] {
        for (code, name) in names {
            assert_eq!(
                written["codes"][address][code]["effects"],
                serde_json::json!([name]),
                "{address}{code}"
            );
        }
    }
}

#[test]
fn written_dialects_read_back_as_equal_dialects() {
    let custom = Dialect::new("shop")
        .unwrap()
        .with_semicolon_comments(false)
        .with_program_delimiters(['$'])
        .and_then(|d| d.with_skip_mark(None))
        .and_then(|d| d.with_axes(['Z', 'q']))
        .and_then(|d| d.with_address(WordRole::Tool, 'E'))
        .and_then(|d| d.with_address(WordRole::LengthOffset, None))
        .and_then(|d| d.without_code('G', dec("18")))
        .and_then(|d| {
            d.with_code(
                'G',
                dec("54.1"),
                Code::new().with_description("Extra offsets")?,
            )
        })
        .and_then(|d| d.with_complete_table('G', false))
        .and_then(|d| d.with_arc_tolerance(Units::Inch, dec("0.0125")))
        .unwrap()
        .with_absolute_arc_centres(true);
    let text = toml::to_string(&custom).unwrap();
    assert!(text.starts_with("format = 2\nname = \"shop\"\n"), "{text}");
    assert!(text.contains("\nlength_offset = \"\"\n"), "{text}");
    assert_eq!(load(&text).unwrap(), custom, "{text}");
    assert_eq!(toml::to_string(&load(&text).unwrap()).unwrap(), text);
}

#[test]
fn a_built_in_dialect_is_written_under_its_name_which_a_file_cannot_take() {
    for name in Dialect::BUILT_IN {
        let dialect = Dialect::built_in(name).unwrap();
        let text = toml::to_string(&dialect).unwrap();
        let message = refused(&text);
        assert!(message.contains("built-in"), "{name}: {message}");
        // Renamed, the file is the built-in dialect under another name.
        let renamed = text.replace(
            &format!("name = \"{name}\""),
            &format!("name = \"copy-of-{name}\""),
        );
        let copy = load(&renamed).unwrap();
        assert_eq!(
            json(&copy).replace(&format!("copy-of-{name}"), name),
            json(&dialect)
        );
    }
}

/// D-5.1: a data file is the complete form plus `revision` and the sources,
/// so without them it reads as its built-in dialect (under another name).
#[test]
fn the_data_files_without_revision_and_sources_read_as_the_built_in_dialects() {
    for name in Dialect::BUILT_IN {
        let path = format!("{}/data/dialects/{name}.toml", env!("CARGO_MANIFEST_DIR"));
        let mut data: toml::Table =
            toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(data.remove("revision").is_some(), "{name}");
        data.insert("name".to_owned(), "data-file".into());
        // Every source, whichever document it names (D-5.2), those of the
        // limit of M codes, the default feed mode and the incremental
        // addresses too.
        for key in [
            "max_m_codes_source",
            "default_feed_mode_source",
            "incremental_addresses_source",
            "words_source",
        ] {
            data.remove(key);
        }
        for (_, table) in data["codes"].as_table_mut().unwrap().iter_mut() {
            for (_, entry) in table.as_table_mut().unwrap().iter_mut() {
                entry.as_table_mut().unwrap().remove("source");
            }
        }
        let text = toml::to_string(&data).unwrap();
        let dialect = load(&text).unwrap_or_else(|error| panic!("{name}: {error}"));
        let built_in = Dialect::built_in(name).unwrap();
        assert_eq!(
            json(&dialect).replace("data-file", name),
            json(&built_in),
            "{name}"
        );
    }
}

// D-3.2: the form based on a built-in dialect.

#[test]
fn a_based_file_says_only_what_differs() {
    let text = r#"
        format = 2
        name = "shop-vmc"
        base = "fanuc-mill"
        base_revision = 6
        axes = ["X", "Y", "Z", "A"]

        [add.G]
        "43.4" = { description = "Tool centre point control" }

        [replace.M]
        "30" = { effects = ["spindle-stop", "coolant-off"], description = "End of program" }

        [remove]
        G = ["15", "16"]
    "#;
    let dialect = load(text).unwrap();
    let mut expected = value(&Dialect::fanuc_mill());
    expected["name"] = "shop-vmc".into();
    expected["axes"] = serde_json::json!(["X", "Y", "Z", "A"]);
    let codes = &mut expected["codes"];
    codes["G"]["43.4"] = serde_json::json!({ "description": "Tool centre point control" });
    codes["M"]["30"] = serde_json::json!({
        "effects": ["spindle-stop", "coolant-off"],
        "description": "End of program"
    });
    for code in ["15", "16"] {
        codes["G"].as_object_mut().unwrap().remove(code).unwrap();
    }
    assert_eq!(value(&dialect), expected);
}

#[test]
fn a_based_file_with_no_changes_is_its_base_under_another_name() {
    for name in Dialect::BUILT_IN {
        let text = format!(
            "format = 2\nname = \"shop\"\nbase = \"{name}\"\nbase_revision = {}\n",
            Dialect::built_in_revision(name).unwrap()
        );
        let dialect = load(&text).unwrap();
        assert_eq!(
            json(&dialect).replace("\"shop\"", &format!("\"{name}\"")),
            json(&Dialect::built_in(name).unwrap())
        );
    }
}

#[test]
fn a_field_of_a_based_file_replaces_the_base_value_whole() {
    // fanuc-mill has axes X Y Z A B C and words T D H F S. The file moves the
    // radius offset to `B`, which its axes no longer use.
    let text = r#"
        format = 2
        name = "shop"
        base = "fanuc-mill"
        base_revision = 6
        axes = ["X", "Y", "Z", "D"]
        complete_codes = ["M"]

        [words]
        tool = "T"
        radius_offset = "B"
        length_offset = "H"
        feed = "F"
        speed = "S"

        [remove]
        M = ["6"]
    "#;
    let dialect = load(text).unwrap();
    assert_eq!(dialect.axes().collect::<String>(), "XYZD");
    assert_eq!(dialect.address(WordRole::RadiusOffset), Some('B'));
    assert!(!dialect.has_complete_table('G') && dialect.has_complete_table('M'));
    // Without `M6` no code changes tools.
    assert!(dialect.code('M', dec("6")).is_none());
    assert!(
        dialect
            .codes()
            .all(|(_, _, entry)| !entry.effects().contains(Effect::ToolChange))
    );
}

// Section 4: refused files.

#[test]
fn the_format_must_be_2() {
    assert_refused(
        &minimal("").replace("format = 2", "format = 3"),
        &["format", "3", "newer"],
    );
    assert_refused(
        &minimal("").replace("format = 2", "format = 1"),
        &["format", "1"],
    );
    assert_refused(
        &minimal("").replace("format = 2", "format = \"2\""),
        &["format", "integer"],
    );
    assert_refused(
        &minimal("").replace("format = 2", "format = 2.0"),
        &["format", "integer"],
    );
}

#[test]
fn unknown_keys_are_refused_at_every_level() {
    assert_refused(&minimal("colour = \"red\""), &["colour"]);
    // Tools change by the codes of `tool-change` (D-1.4): no key says how.
    assert_refused(&minimal("tool_change = \"m6\""), &["tool_change"]);
    assert_refused(
        &minimal("").replace("speed = \"S\"", "speed = \"S\"\nspindle = \"S\""),
        &["spindle"],
    );
    assert_refused(
        &complete(&format!(
            "{WORDS}\n[codes]\nG = {{ \"0\" = {{ effect = [\"rapid\"] }} }}\nM = {{}}\n"
        )),
        &["effect"],
    );
    assert_refused(&minimal("").replace("[codes]", "[codes]\nT = {}"), &["T"]);
    assert_refused(
        "format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 6\n[add.T]\n\"1\" = {}\n",
        &["T"],
    );
}

#[test]
fn the_keys_of_nctab_profiles_are_pointed_to_their_reader() {
    for key in [
        "id = \"shop\"",
        "gcodes = {}",
        "mcodes = {}",
        "toolchange_patterns = []",
        "tool_word = \"T\"",
        "planes = {}",
    ] {
        let name = key.split(' ').next().unwrap();
        assert_refused(&minimal(key), &[name, "format", "nctab"]);
    }
}

// D-3.1, M-1.2: `""` is a role without an address.

#[test]
fn an_empty_word_address_is_a_role_without_one() {
    let text = minimal("").replace("length_offset = \"H\"", "length_offset = \"\"");
    let dialect = load(&text).unwrap();
    assert_eq!(dialect.address(WordRole::LengthOffset), None);
    assert_eq!(dialect.address(WordRole::RadiusOffset), Some('D'));
    // So in a file based on a built-in dialect, which frees `H` for `C`.
    let lathe = load(
        "format = 2\nname = \"lathe\"\nbase = \"fanuc-mill\"\nbase_revision = 6\n\
         incremental_addresses = { X = \"U\", C = \"H\" }\n\
         [words]\ntool = \"T\"\nradius_offset = \"\"\nlength_offset = \"\"\n\
         feed = \"F\"\nspeed = \"S\"\n",
    )
    .unwrap();
    assert_eq!(lathe.incremental_axis('H'), Some('C'));
    assert_eq!(lathe.address(WordRole::RadiusOffset), None);
    assert_eq!(
        toml::to_string(&load(&toml::to_string(&lathe).unwrap()).unwrap()).unwrap(),
        toml::to_string(&lathe).unwrap()
    );
}

#[test]
fn missing_keys_are_named() {
    for key in [
        "name",
        "comment",
        "program_delimiters",
        "block_skip",
        "block_number",
        "axes",
        "arc_centres",
        "arc_tolerance_mm",
        "arc_tolerance_inch",
        "radius_tolerance_mm",
        "radius_tolerance_inch",
        "default_units",
        "default_plane",
        "complete_codes",
    ] {
        let text = without_lines(&minimal(""), &format!("{key} = "));
        assert_refused(&text, &[key]);
    }
    assert_refused(&complete("[codes]\nG = {}\nM = {}\n"), &["words"]);
    assert_refused(&complete(WORDS), &["codes"]);
    assert_refused(&complete(&format!("{WORDS}\n[codes]\nG = {{}}\n")), &["M"]);
    assert_refused(&minimal("").replace("feed = \"F\"\n", ""), &["feed"]);
    let based = "format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 6\n";
    for key in ["name", "base_revision"] {
        let text = without_lines(based, key);
        assert_refused(&text, &[key]);
    }
    assert_refused(
        "format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 6\n[words]\ntool = \"T\"\n",
        &["radius_offset"],
    );
}

#[test]
fn the_two_forms_are_not_mixed() {
    assert_refused(
        &minimal("base = \"fanuc-mill\"\nbase_revision = 6"),
        &["codes", "base"],
    );
    assert_refused(&minimal("base_revision = 5"), &["base_revision", "base"]);
    for table in ["add", "replace"] {
        assert_refused(
            &format!("{}\n[{table}.G]\n\"4\" = {{}}\n", minimal("")),
            &[table, "base"],
        );
    }
    assert_refused(
        &format!("{}\n[remove]\nG = [\"4\"]\n", minimal("")),
        &["remove", "base"],
    );
}

#[test]
fn the_base_is_a_built_in_dialect_at_its_current_revision() {
    assert_refused(
        "format = 2\nname = \"shop\"\nbase = \"fanuc-lathe\"\nbase_revision = 5\n",
        &["fanuc-lathe", "fanuc-mill"],
    );
    let message =
        refused("format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 5\n");
    for needle in ["base_revision", "5", "revision 6", "changelog"] {
        assert!(message.contains(needle), "{message}");
    }
}

#[test]
fn code_keys_are_in_shortest_form() {
    for (key, needles) in [
        ("\"01\"", &["\"01\"", "\"1\""][..]),
        ("\"G1\"", &["\"G1\"", "\"1\""]),
        ("\"g1\"", &["\"g1\"", "\"1\""]),
        ("\"54.10\"", &["\"54.10\"", "\"54.1\""]),
        ("\"1.0\"", &["\"1.0\"", "\"1\""]),
        ("\"x\"", &["\"x\""]),
        ("\"-1\"", &["\"-1\""]),
        ("\"1e2\"", &["\"1e2\""]),
        ("\"\"", &["\"\""]),
    ] {
        let text = complete(&format!("{WORDS}\n[codes.G]\n{key} = {{}}\n[codes.M]\n"));
        assert_refused(&text, needles);
    }
    // In TOML an unquoted 54.1 is a table `54` holding `1`.
    let text = complete(&format!("{WORDS}\n[codes.G]\n54.1 = {{}}\n[codes.M]\n"));
    assert_refused(&text, &["\"54.1\""]);
}

#[test]
fn code_conflicts_in_a_based_file_are_refused() {
    let based = |tables: &str| {
        format!("format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 6\n{tables}")
    };
    assert_refused(&based("[add.G]\n\"0\" = {}\n"), &["add", "G0", "replace"]);
    assert_refused(
        &based("[replace.G]\n\"999\" = {}\n"),
        &["replace", "G999", "add"],
    );
    assert_refused(&based("[remove]\nM = [\"999\"]\n"), &["remove", "M999"]);
    assert_refused(
        &based("[replace.G]\n\"4\" = {}\n[remove]\nG = [\"4\"]\n"),
        &["G4", "replace", "remove"],
    );
    assert_refused(
        &based("[remove]\nG = [\"4\", \"4\"]\n"),
        &["remove", "G4", "twice"],
    );
    assert_refused(&based("[remove]\nG = [\"04\"]\n"), &["\"04\"", "\"4\""]);
}

#[test]
fn effects_are_named_and_consistent() {
    for (entry, needles) in [
        ("\"0\" = { effects = [\"warp\"] }", &["warp"][..]),
        ("\"0\" = { effects = [\"rapid\", \"linear\"] }", &["group"]),
        ("\"0\" = { effects = [\"rapid\", \"rapid\"] }", &["twice"]),
        (
            "\"54.1\" = { effects = [\"rapid\", \"cycle\"] }",
            &["G54.1", "cycle"],
        ),
        (
            "\"70000\" = { effects = [\"cycle\"] }",
            &["G70000", "cycle"],
        ),
    ] {
        let text = complete(&format!("{WORDS}\n[codes.G]\n{entry}\n[codes.M]\n"));
        assert_refused(&text, needles);
    }
}

#[test]
fn descriptions_are_one_short_line() {
    let long = "x".repeat(81);
    for description in ["", "line\\nbreak", "tab\\there", long.as_str()] {
        let text = complete(&format!(
            "{WORDS}\n[codes.G]\n\"4\" = {{ description = \"{description}\" }}\n[codes.M]\n"
        ));
        assert_refused(&text, &["G4", "description"]);
    }
    let text = complete(&format!(
        "{WORDS}\n[codes.G]\n\"4\" = {{ description = \"{}\" }}\n[codes.M]\n",
        "x".repeat(80)
    ));
    assert!(load(&text).is_ok());
}

#[test]
fn complete_tables_name_g_and_m_once() {
    let with = |list: &str| {
        minimal("").replace("complete_codes = []", &format!("complete_codes = {list}"))
    };
    assert_refused(&with("[\"T\"]"), &["complete_codes", "T"]);
    assert_refused(&with("[\"g\"]"), &["complete_codes", "g"]);
    assert_refused(&with("[\"G\", \"G\"]"), &["complete_codes", "twice"]);
    assert!(
        load(&with("[\"M\", \"G\"]"))
            .unwrap()
            .has_complete_table('G')
    );
}

#[test]
fn decimals_are_strings_of_at_least_0() {
    assert_refused(
        &minimal("").replace("arc_tolerance_mm = \"0.002\"", "arc_tolerance_mm = 0.002"),
        &["arc_tolerance_mm", "\"0.002\""],
    );
    assert_refused(
        &minimal("").replace(
            "radius_tolerance_inch = \"0.0003\"",
            "radius_tolerance_inch = 1",
        ),
        &["radius_tolerance_inch", "\"1\""],
    );
    assert_refused(
        &minimal("").replace("\"0.003\"", "\"-0.003\""),
        &["radius_tolerance_mm", "at least 0"],
    );
    assert_refused(
        &minimal("").replace("\"0.0002\"", "\"-0.0002\""),
        &["arc_tolerance_inch", "at least 0"],
    );
    assert_refused(
        &minimal("").replace("\"0.002\"", "\"0.0.2\""),
        &["arc_tolerance_mm"],
    );
}

#[test]
fn a_tolerance_has_a_key_for_each_unit_system() {
    // The key of 0.3 is told the keys of format 2 (D-4, case 2).
    assert_refused(
        &minimal("").replace(
            "arc_tolerance_mm = \"0.002\"\narc_tolerance_inch = \"0.0002\"",
            "arc_tolerance = \"0.002\"",
        ),
        &["arc_tolerance", "arc_tolerance_mm", "arc_tolerance_inch"],
    );
    assert_refused(
        &minimal("arc_tolerance = \"0.002\""),
        &["arc_tolerance", "arc_tolerance_mm", "arc_tolerance_inch"],
    );
    assert_refused(
        &minimal("").replace(
            "radius_tolerance_mm = \"0.003\"\nradius_tolerance_inch = \"0.0003\"",
            "radius_tolerance = \"0.001\"",
        ),
        &["radius_tolerance"],
    );
}

#[test]
fn a_based_file_may_change_one_tolerance() {
    let text = "format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 6\n\
                arc_tolerance_inch = \"0.0005\"\nradius_tolerance_mm = \"0.002\"\n";
    let dialect = load(text).unwrap();
    assert_eq!(dialect.arc_tolerance(Units::Inch), dec("0.0005"));
    assert_eq!(dialect.arc_tolerance(Units::Millimetre), dec("0.002"));
    assert_eq!(dialect.radius_tolerance(Units::Millimetre), dec("0.002"));
    assert_eq!(dialect.radius_tolerance(Units::Inch), dec("0.0003"));
}

#[test]
fn names_follow_d_1_2() {
    assert_refused(
        &minimal("").replace("\"shop-lathe\"", "\"Shop\""),
        &["name", "a-z"],
    );
    assert_refused(
        &minimal("").replace("\"shop-lathe\"", "\"fanuc-turn\""),
        &["name", "built-in"],
    );
    assert_refused(
        "format = 2\nname = \"generic-iso\"\nbase = \"generic-iso\"\nbase_revision = 6\n",
        &["name", "built-in"],
    );
}

#[test]
fn values_outside_their_lists_are_refused() {
    for (from, to, needles) in [
        (
            "arc_centres = \"incremental\"",
            "arc_centres = \"relative\"",
            &["arc_centres", "relative"][..],
        ),
        (
            "default_units = \"mm\"",
            "default_units = \"cm\"",
            &["default_units", "cm"],
        ),
        (
            "default_plane = \"zx\"",
            "default_plane = \"xz\"",
            &["default_plane", "xz"],
        ),
        (
            "default_plane = \"zx\"",
            "default_plane = \"ZX\"",
            &["default_plane", "ZX"],
        ),
        (
            "comment = [\";\", \"()\"]",
            "comment = [\"//\"]",
            &["comment", "//"],
        ),
        (
            "comment = [\";\", \"()\"]",
            "comment = [\";\", \";\"]",
            &["comment", "twice"],
        ),
        (
            "block_skip = \"/\"",
            "block_skip = \"//\"",
            &["block_skip", "one character"],
        ),
        (
            "block_number = \"N\"",
            "block_number = \"NN\"",
            &["block_number", "one character"],
        ),
        (
            "axes = [\"X\", \"Z\", \"C\"]",
            "axes = [\"X\", \"ZZ\"]",
            &["axes", "one character"],
        ),
    ] {
        assert_refused(&minimal("").replace(from, to), needles);
    }
}

#[test]
fn the_resulting_dialect_is_consistent() {
    for (from, to, needles) in [
        (
            "axes = [\"X\", \"Z\", \"C\"]",
            "axes = [\"X\", \"Z\", \"T\"]",
            &["axes", "'T'", "another role"][..],
        ),
        (
            "axes = [\"X\", \"Z\", \"C\"]",
            "axes = [\"X\", \"x\"]",
            &["axes", "'X'", "twice"],
        ),
        (
            "block_number = \"N\"",
            "block_number = \"G\"",
            &["block_number", "'G'", "another role"],
        ),
        (
            "block_skip = \"/\"",
            "block_skip = \"%\"",
            &["'%'", "program delimiter"],
        ),
        (
            "program_delimiters = [\"%\"]",
            "program_delimiters = [\"%\", \"%\"]",
            &["program_delimiters", "twice"],
        ),
    ] {
        assert_refused(&minimal("").replace(from, to), needles);
    }
    assert_refused(
        &minimal("").replace("feed = \"F\"", "feed = \"T\""),
        &["feed", "'T'", "another role"],
    );
}

#[test]
fn a_based_file_may_change_the_default_units_and_plane() {
    let text = "format = 2\nname = \"shop\"\nbase = \"fanuc-turn\"\nbase_revision = 5\n\
                default_units = \"inch\"\n";
    let dialect = load(text).unwrap();
    assert_eq!(dialect.default_units(), Units::Inch);
    assert_eq!(dialect.default_plane(), Plane::ZX);
    let text = "format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 6\n\
                default_plane = \"yz\"\n";
    let dialect = load(text).unwrap();
    assert_eq!(dialect.default_units(), Units::Millimetre);
    assert_eq!(dialect.default_plane(), Plane::YZ);
}
