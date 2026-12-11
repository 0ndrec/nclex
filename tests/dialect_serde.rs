//! Dialect files of nclex 0.3, without `format` (dialect specification, D-3.6):
//! read by the nctab adapter with the differences that keep every 0.3 file
//! loading as it did, and written in format 2.
#![cfg(feature = "serde")]

use nclex::dialect::Dialect;
use nclex::dialect::nctab::Profile;
use nclex::modal::{Distance, Effect, Units};
use nclex::number::Decimal;

fn load(text: &str) -> Result<Dialect, toml::de::Error> {
    toml::from_str(text)
}

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// The dialect the adapter reads from `text` with the label added if missing
/// and, if the text has no `axes`, the axes of 0.3's default.
fn adapter(text: &str) -> Dialect {
    // Added at the top, before any table.
    let mut profile = text.to_owned();
    if !text.contains("label") {
        profile = format!("label = \"\"\n{profile}");
    }
    if !text.contains("axes") {
        profile = format!(
            "axes = [\"X\", \"Y\", \"Z\", \"A\", \"B\", \"C\", \"U\", \"V\", \"W\"]\n{profile}"
        );
    }
    toml::from_str::<Profile>(&profile)
        .unwrap_or_else(|error| panic!("{profile}: {error}"))
        .into_dialect()
}

fn profile_text(name: &str) -> String {
    let path = format!(
        "{}/tests/data/nctab-profiles/{name}.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn nctab_profiles_load_as_the_adapter_reads_them() {
    for name in Dialect::BUILT_IN {
        let text = profile_text(name);
        assert_eq!(load(&text).unwrap(), adapter(&text), "{name}");
    }
}

#[test]
fn the_form_of_0_3_is_the_adapter_with_its_differences() {
    for text in [
        r#"id = "shop""#,
        r#"id = "shop"
           comment = [";"]
           program_delimiters = ["%", "$"]
           skip_address = ""
           block_number = "n"
           axes = ["x", "Z"]
           arc_r = true"#,
        r#"id = "shop"
           tool_word = "q"
           radius_comp = "E"
           length_comp = "L"
           feed = "f"
           spindle = "P"
           absolute = "G900"
           incremental = "g901"
           arc_center_absolute = true
           planes = { G17 = "XY", G170 = "YZ" }"#,
        r#"id = "shop"
           [gcodes]
           G00 = "Rapid"
           G04 = "Dwell""#,
    ] {
        assert_eq!(load(text).unwrap(), adapter(text), "{text}");
    }
}

#[test]
fn only_the_id_is_required() {
    let dialect = load(r#"id = "shop""#).unwrap();
    assert_eq!(dialect.name(), "shop");
    let error = load(r#"comment = [";"]"#).unwrap_err();
    assert!(error.message().contains("id"), "{error}");
}

#[test]
fn the_id_is_any_text_as_in_0_3() {
    assert_eq!(load(r#"id = "My Mill""#).unwrap().name(), "My Mill");
    assert_eq!(load(r#"id = "fanuc-mill""#).unwrap().name(), "fanuc-mill");
}

#[test]
fn the_axes_default_to_those_of_0_3() {
    let dialect = load(r#"id = "shop""#).unwrap();
    assert_eq!(dialect.axes().collect::<String>(), "XYZABCUVW");
}

#[test]
fn the_tool_change_comes_from_the_nctab_patterns() {
    // Whether a code changes tools: `M6`, the only one that can.
    let changes = |dialect: Dialect| {
        let by_m6 = dialect.effects('M', 6).contains(Effect::ToolChange);
        let changers = dialect
            .codes()
            .filter(|(_, _, entry)| entry.effects().contains(Effect::ToolChange))
            .count();
        assert_eq!(changers, usize::from(by_m6));
        by_m6
    };
    let with = |patterns: &str| {
        changes(load(&format!("id = \"shop\"\ntoolchange_patterns = {patterns}")).unwrap())
    };
    assert!(changes(load(r#"id = "shop""#).unwrap()));
    assert!(!with(r#"["T{num}"]"#));
    assert!(with(r#"["t{num}", "m06"]"#));
    assert!(!with("[]"));
}

#[test]
fn a_distance_mode_can_be_left_without_a_code() {
    let dialect = load("id = \"shop\"\nincremental = \"\"").unwrap();
    assert!(dialect.code('G', dec("91")).is_none());
    assert!(
        dialect
            .effects('G', 90)
            .contains(Effect::Distance(Distance::Absolute))
    );
}

#[test]
fn a_delimiter_may_reuse_the_default_skip_mark_when_skip_is_off() {
    let dialect = load("id = \"odd\"\nprogram_delimiters = [\"/\"]\nskip_address = \"\"").unwrap();
    assert!(dialect.is_program_delimiter('/'));
    assert_eq!(dialect.skip_mark(), None);
}

#[test]
fn the_arc_tolerance_is_a_number_or_a_string_of_a_decimal() {
    // One value in program units, as in 0.3: the tolerance of both unit
    // systems (D-3.6).
    let tolerance = |text: &str| {
        let dialect = load(&format!("id = \"x\"\n{text}")).unwrap();
        [Units::Millimetre, Units::Inch].map(|units| dialect.arc_tolerance(units).to_string())
    };
    assert_eq!(tolerance("arc_tolerance = 0.005"), ["0.005", "0.005"]);
    assert_eq!(
        tolerance("arc_tolerance = \"0.0001\""),
        ["0.0001", "0.0001"]
    );
    assert_eq!(tolerance("arc_tolerance = 0"), ["0", "0"]);
    assert_eq!(tolerance("arc_tolerance = 1e-4"), ["0.0001", "0.0001"]);
    // Without it, the built-in tolerances (D-6.2).
    assert_eq!(tolerance(""), ["0.002", "0.0002"]);
    let dialect = load("id = \"x\"\narc_tolerance = 0.005").unwrap();
    assert_eq!(
        dialect.radius_tolerance(Units::Millimetre).to_string(),
        "0.001"
    );
    assert_eq!(dialect.radius_tolerance(Units::Inch).to_string(), "0.0001");
}

#[test]
fn unknown_keys_are_refused() {
    // 0.3 ignored them; 0.3.1 announced that 0.4 refuses them.
    let error = load("id = \"shop\"\ncolour = \"red\"").unwrap_err();
    assert!(error.message().contains("colour"), "{error}");
}

#[test]
fn the_keys_of_format_2_ask_for_format_2() {
    for key in [
        "name = \"shop\"",
        "base = \"fanuc-mill\"",
        "block_skip = \"/\"",
        "codes = {}",
        "words = {}",
    ] {
        let error = load(&format!("id = \"shop\"\n{key}")).unwrap_err();
        let name = key.split(' ').next().unwrap();
        assert!(error.message().contains(name), "{key}: {error}");
        assert!(error.message().contains("format = 2"), "{key}: {error}");
    }
}

#[test]
fn invalid_values_are_rejected_with_a_reason() {
    for (text, reason) in [
        ("comment = [\"//\"]", "comment"),
        ("skip_address = \"#\"", "skip mark"),
        ("skip_address = \"//\"", "one character"),
        ("program_delimiters = [\"%%\"]", "one character"),
        ("block_number = \"1\"", "address"),
        (
            "program_delimiters = [\"/\"]",
            "both the skip mark and a program delimiter",
        ),
        ("axes = [\"XY\"]", "one character"),
        ("axes = [\"1\"]", "axis"),
        ("tool_word = \"TT\"", "one character"),
        ("feed = \"1\"", "address"),
        ("planes = { G17 = \"XZ\" }", "plane"),
        ("planes = { M17 = \"XY\" }", "G code"),
        ("absolute = \"G90.1\"", "effects"),
        ("incremental = \"G99999\"", "effects"),
        ("absolute = \"X90\"", "G code"),
        ("arc_tolerance = -0.001", "arc_tolerance"),
        ("arc_tolerance = \"0.0.1\"", "arc_tolerance"),
        ("units = \"furlong\"", "furlong"),
    ] {
        let text = format!("id = \"x\"\n{text}");
        let error = load(&text).unwrap_err();
        assert!(error.message().contains(reason), "{text}: {error}");
    }
}

#[test]
fn files_of_0_3_are_written_in_format_2() {
    let dialect = load(&profile_text("haas-mill").replace("haas-mill", "shop-haas")).unwrap();
    let text = toml::to_string(&dialect).unwrap();
    assert!(
        text.starts_with("format = 2\nname = \"shop-haas\"\n"),
        "{text}"
    );
    assert_eq!(load(&text).unwrap(), dialect);
}
