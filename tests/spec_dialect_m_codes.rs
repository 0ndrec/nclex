//! The M codes a block may have (dialect specification, D-1.5), in dialect
//! values, files and the built-in dialects.
#![cfg(feature = "serde")]

use core::num::NonZeroU8;

use nclex::dialect::Dialect;
use nclex::dialect::nctab::Profile;

fn load(text: &str) -> Result<Dialect, toml::de::Error> {
    toml::from_str(text)
}

fn limit(n: u8) -> Option<NonZeroU8> {
    NonZeroU8::new(n)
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

// D-1.5: the value.

#[test]
fn generic_iso_allows_four_haas_mill_one_and_the_others_no_limit() {
    for name in Dialect::BUILT_IN {
        let expected = match name {
            "generic-iso" => limit(4),
            "haas-mill" => limit(1),
            _ => None,
        };
        assert_eq!(
            Dialect::built_in(name).unwrap().max_m_codes(),
            expected,
            "{name}"
        );
    }
    // Dialect::new takes generic-iso's values, its limit included.
    assert_eq!(Dialect::new("shop").unwrap().max_m_codes(), limit(4));
    assert_eq!(Dialect::default().max_m_codes(), limit(4));
}

#[test]
fn a_dialect_sets_and_clears_its_limit() {
    let one = Dialect::new("shop").unwrap().with_max_m_codes(limit(1));
    assert_eq!(one.max_m_codes(), limit(1));
    let none = one.with_max_m_codes(None);
    assert_eq!(none.max_m_codes(), None);
    // 0 is no limit, as in files.
    let zero = Dialect::fanuc_mill().with_max_m_codes(NonZeroU8::new(0));
    assert_eq!(zero, Dialect::fanuc_mill());
}

// D-3.1, D-3.2: the key.

#[test]
fn a_complete_file_may_leave_the_key_out() {
    assert_eq!(load(&complete("")).unwrap().max_m_codes(), None);
    assert_eq!(
        load(&complete("max_m_codes = 0")).unwrap().max_m_codes(),
        None
    );
    assert_eq!(
        load(&complete("max_m_codes = 1")).unwrap().max_m_codes(),
        limit(1)
    );
    assert_eq!(
        load(&complete("max_m_codes = 255")).unwrap().max_m_codes(),
        limit(255)
    );
}

#[test]
fn a_based_file_keeps_or_replaces_the_base_limit() {
    assert_eq!(
        load(&based("generic-iso", "")).unwrap().max_m_codes(),
        limit(4)
    );
    assert_eq!(
        load(&based("generic-iso", "max_m_codes = 0"))
            .unwrap()
            .max_m_codes(),
        None
    );
    assert_eq!(
        load(&based("generic-iso", "max_m_codes = 2"))
            .unwrap()
            .max_m_codes(),
        limit(2)
    );
    assert_eq!(
        load(&based("fanuc-mill", "max_m_codes = 1"))
            .unwrap()
            .max_m_codes(),
        limit(1)
    );
}

#[test]
fn the_key_is_an_integer_from_0_to_255() {
    for value in ["256", "-1", "\"1\"", "1.5", "true"] {
        let text = complete(&format!("max_m_codes = {value}"));
        let message = load(&text).unwrap_err().to_string();
        assert!(message.contains("max_m_codes"), "{value}: {message}");
    }
    let message = load(&based("fanuc-mill", "max_m_codes = 300"))
        .unwrap_err()
        .to_string();
    assert!(message.contains("max_m_codes"), "{message}");
}

#[test]
fn the_files_of_nctab_and_of_0_3_give_no_limit() {
    let profile: Profile = toml::from_str("id = \"shop\"\nlabel = \"Shop\"\n").unwrap();
    assert_eq!(profile.into_dialect().max_m_codes(), None);
    assert_eq!(load("id = \"old-shop\"\n").unwrap().max_m_codes(), None);
}

// D-3.5: writing.

#[test]
fn the_key_is_written_only_with_a_limit_after_complete_codes() {
    let without = Dialect::fanuc_mill();
    let text = toml::to_string(&without).unwrap();
    assert!(!text.contains("max_m_codes"), "{text}");
    let with = Dialect::new("shop").unwrap().with_max_m_codes(limit(1));
    let text = toml::to_string(&with).unwrap();
    let at = |key: &str| text.find(key).unwrap_or_else(|| panic!("{key}\n{text}"));
    assert!(text.contains("\nmax_m_codes = 1\n"), "{text}");
    assert!(at("complete_codes") < at("max_m_codes"));
    assert!(at("max_m_codes") < at("[words]"));
    for dialect in [without, with, Dialect::generic_iso().with_max_m_codes(None)] {
        let text = toml::to_string(&dialect).unwrap();
        let own = text.replacen(
            &format!("name = \"{}\"", dialect.name()),
            "name = \"copy\"",
            1,
        );
        let read = load(&own).unwrap().max_m_codes();
        assert_eq!(read, dialect.max_m_codes(), "{text}");
    }
    // The order of keys in JSON too.
    let json = serde_json::to_string(&Dialect::generic_iso()).unwrap();
    let at = |key: &str| json.find(key).unwrap();
    assert!(at("\"complete_codes\"") < at("\"max_m_codes\":4"));
    assert!(at("\"max_m_codes\"") < at("\"words\""));
}
