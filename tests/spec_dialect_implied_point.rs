//! The addresses of an implied decimal point (dialect specification, D-1.6),
//! in dialect values, files and the built-in dialects.
#![cfg(feature = "serde")]

use nclex::dialect::nctab::Profile;
use nclex::dialect::{Dialect, DialectErrorKind};

fn load(text: &str) -> Result<Dialect, toml::de::Error> {
    toml::from_str(text)
}

fn named(dialect: &Dialect) -> String {
    dialect.implied_point().collect()
}

/// A complete file with no codes, and `extra` after `complete_codes`.
fn complete(extra: &str) -> String {
    format!(
        r#"format = 2
name = "shop"
comment = [";", "()"]
program_delimiters = ["%"]
block_skip = "/"
block_number = "N"
axes = ["X", "Y", "Z"]
arc_centres = "incremental"
arc_tolerance_mm = "0.002"
arc_tolerance_inch = "0.0002"
radius_tolerance_mm = "0.001"
radius_tolerance_inch = "0.0001"
default_units = "mm"
default_plane = "xy"
complete_codes = []
{extra}

[words]
tool = "T"
radius_offset = "D"
length_offset = "H"
feed = "F"
speed = "S"

[codes]
G = {{}}
M = {{}}
"#
    )
}

/// A file based on `base` at its current revision, with `extra`.
fn based(base: &str, extra: &str) -> String {
    format!(
        "format = 2\nname = \"shop\"\nbase = \"{base}\"\nbase_revision = {}\n{extra}\n",
        Dialect::built_in_revision(base).unwrap()
    )
}

// D-1.6: the value.

#[test]
fn no_built_in_dialect_names_an_address() {
    for name in Dialect::BUILT_IN {
        assert_eq!(named(&Dialect::built_in(name).unwrap()), "", "{name}");
    }
    assert_eq!(named(&Dialect::new("shop").unwrap()), "");
    assert_eq!(named(&Dialect::default()), "");
}

#[test]
fn a_dialect_names_letters_in_upper_case_in_order() {
    let dialect = Dialect::new("shop")
        .unwrap()
        .with_implied_point(['z', 'X', 'F'])
        .unwrap();
    assert_eq!(named(&dialect), "FXZ");
    // A list replaces the last one; an empty list names none.
    let dialect = dialect.with_implied_point(['R']).unwrap();
    assert_eq!(named(&dialect), "R");
    assert_eq!(named(&dialect.with_implied_point([]).unwrap()), "");
}

#[test]
fn the_addresses_are_letters_other_than_g_and_m_none_twice() {
    let refused = |addresses: &[char]| {
        Dialect::new("shop")
            .unwrap()
            .with_implied_point(addresses.iter().copied())
            .unwrap_err()
            .kind()
    };
    assert_eq!(refused(&['X', '1']), DialectErrorKind::InvalidAddress('1'));
    assert_eq!(refused(&['é']), DialectErrorKind::InvalidAddress('é'));
    assert_eq!(refused(&['G']), DialectErrorKind::ImpliedPointOnCode('G'));
    assert_eq!(refused(&['m']), DialectErrorKind::ImpliedPointOnCode('M'));
    assert_eq!(refused(&['X', 'x']), DialectErrorKind::RepeatedItem('X'));
    // Any other letter, whatever its role in the dialect.
    let all: Vec<char> = ('A'..='Z').filter(|&c| c != 'G' && c != 'M').collect();
    let dialect = Dialect::new("shop")
        .unwrap()
        .with_implied_point(all)
        .unwrap();
    assert_eq!(named(&dialect).len(), 24);
}

#[test]
fn a_refused_list_leaves_nothing_behind() {
    let dialect = Dialect::new("shop")
        .unwrap()
        .with_implied_point(['X'])
        .unwrap();
    assert!(dialect.clone().with_implied_point(['Y', 'G']).is_err());
    assert_eq!(named(&dialect), "X");
}

// D-3.1, D-3.2: the key.

#[test]
fn a_complete_file_may_leave_the_key_out() {
    assert_eq!(named(&load(&complete("")).unwrap()), "");
    assert_eq!(named(&load(&complete("implied_point = []")).unwrap()), "");
    let text = complete(r#"implied_point = ["Z", "x"]"#);
    assert_eq!(named(&load(&text).unwrap()), "XZ");
}

#[test]
fn a_based_file_keeps_or_replaces_the_list() {
    assert_eq!(named(&load(&based("fanuc-mill", "")).unwrap()), "");
    let text = based("fanuc-mill", r#"implied_point = ["X", "Y", "Z"]"#);
    assert_eq!(named(&load(&text).unwrap()), "XYZ");
}

#[test]
fn the_key_is_a_list_of_letters_other_than_g_and_m() {
    for value in [
        r#"["1"]"#,
        r#"["G"]"#,
        r#"["X", "X"]"#,
        r#"["XY"]"#,
        r#"[""]"#,
        r#""X""#,
        "[1]",
    ] {
        let text = complete(&format!("implied_point = {value}"));
        let message = load(&text).unwrap_err().to_string();
        assert!(message.contains("implied_point"), "{value}: {message}");
    }
}

#[test]
fn the_files_of_nctab_and_of_0_3_name_none() {
    let profile: Profile = toml::from_str("id = \"shop\"\nlabel = \"Shop\"\n").unwrap();
    assert_eq!(named(&profile.into_dialect()), "");
    assert_eq!(named(&load("id = \"old-shop\"\n").unwrap()), "");
    // The key is one of format 2.
    let message = load("id = \"old-shop\"\nimplied_point = [\"X\"]\n")
        .unwrap_err()
        .to_string();
    assert!(message.contains("`implied_point` is a key of dialect files of format 2"));
}

// D-3.5: writing.

#[test]
fn the_key_is_written_only_when_it_names_an_address() {
    let none = Dialect::fanuc_mill();
    let text = toml::to_string(&none).unwrap();
    assert!(!text.contains("implied_point"), "{text}");
    let some = Dialect::new("shop")
        .unwrap()
        .with_implied_point(['Z', 'X'])
        .unwrap();
    let text = toml::to_string(&some).unwrap();
    let at = |key: &str| text.find(key).unwrap_or_else(|| panic!("{key}\n{text}"));
    assert!(
        text.contains("\nimplied_point = [\"X\", \"Z\"]\n"),
        "{text}"
    );
    // After the limit of M codes, before the words.
    assert!(at("max_m_codes") < at("implied_point"));
    assert!(at("implied_point") < at("[words]"));
    assert_eq!(load(&text).unwrap(), some);
    let json = serde_json::to_string(&some).unwrap();
    assert!(json.contains(r#""implied_point":["X","Z"]"#), "{json}");
}
