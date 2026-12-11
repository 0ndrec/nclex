//! Dialect files read in two steps, with a base of the caller's own (dialect
//! specification, D-3.2 and D-3.7).
#![cfg(feature = "serde")]

use nclex::dialect::{Dialect, DialectFile, DialectFileError};
use nclex::modal::{Effect, Units};
use serde_json::Value;

/// The first step: the file as a file.
fn file(text: &str) -> DialectFile {
    toml::from_str(text).unwrap_or_else(|error| panic!("{text}\n{error}"))
}

/// One step: the file as a dialect.
fn load(text: &str) -> Result<Dialect, toml::de::Error> {
    toml::from_str(text)
}

/// The dialect as a JSON value, to compare without regard to key order.
fn value(dialect: &Dialect) -> Value {
    serde_json::to_value(dialect).unwrap()
}

/// `result` is an error whose message holds every one of `needles`.
fn assert_error(result: Result<Dialect, DialectFileError>, needles: &[&str]) {
    let message = match result {
        Ok(dialect) => panic!("read as {dialect:?}"),
        Err(error) => error.to_string(),
    };
    for needle in needles {
        assert!(
            message.contains(needle),
            "refused with {message:?}, which does not say {needle:?}"
        );
    }
}

/// `fanuc-mill`'s current revision.
fn fanuc_revision() -> u32 {
    Dialect::built_in_revision("fanuc-mill").unwrap()
}

/// The shop's own base, on `fanuc-mill`: a fourth axis and a coolant code.
fn common_text() -> String {
    format!(
        "format = 2\nname = \"shop-common\"\nbase = \"fanuc-mill\"\nbase_revision = {}\n\
         axes = [\"X\", \"Y\", \"Z\", \"A\"]\n\n[add.M]\n\"88\" = {{ effects = [\"coolant-on\"] }}\n",
        fanuc_revision()
    )
}

fn common() -> Dialect {
    load(&common_text()).unwrap()
}

/// A machine based on the shop's own base.
const MACHINE: &str = r#"
format = 2
name = "vmc-3"
base = "shop-common"
default_units = "inch"

[add.M]
"89" = { effects = ["coolant-off"] }

[remove]
G = ["15"]
"#;

// D-3.2, D-3.7: a base of the caller's own.

#[test]
fn a_file_based_on_a_dialect_of_ones_own() {
    let machine = file(MACHINE);
    assert_eq!(machine.base(), Some("shop-common"));
    let common = common();
    let dialect = machine.based_on(&common).unwrap();
    let mut expected = value(&common);
    expected["name"] = "vmc-3".into();
    expected["default_units"] = "inch".into();
    expected["codes"]["M"]["89"] = serde_json::json!({ "effects": ["coolant-off"] });
    expected["codes"]["G"]
        .as_object_mut()
        .unwrap()
        .remove("15")
        .unwrap();
    assert_eq!(value(&dialect), expected);
    // What the base holds and the file does not change.
    assert_eq!(dialect.axes().collect::<String>(), "XYZA");
    assert!(dialect.effects('M', 88).contains(Effect::Coolant(true)));
    assert!(dialect.effects('M', 89).contains(Effect::Coolant(false)));
    assert_eq!(dialect.default_units(), Units::Inch);
}

#[test]
fn bases_chain_and_may_be_built_in_code() {
    let machine = file(MACHINE).based_on(&common()).unwrap();
    let cell = file("format = 2\nname = \"cell-1\"\nbase = \"vmc-3\"\nblock_skip = \"\"\n")
        .based_on(&machine)
        .unwrap();
    assert_eq!(cell.name(), "cell-1");
    assert_eq!(cell.skip_mark(), None);
    assert!(cell.effects('M', 89).contains(Effect::Coolant(false)));
    // A base built in code, with no file of its own.
    let built = Dialect::new("shop-common")
        .unwrap()
        .with_semicolon_comments(false);
    let dialect = file("format = 2\nname = \"vmc-4\"\nbase = \"shop-common\"\n")
        .based_on(&built)
        .unwrap();
    let mut expected = value(&built);
    expected["name"] = "vmc-4".into();
    assert_eq!(value(&dialect), expected);
}

#[test]
fn a_dialect_based_on_one_of_ones_own_is_written_complete() {
    let dialect = file(MACHINE).based_on(&common()).unwrap();
    let text = toml::to_string(&dialect).unwrap();
    assert!(!text.contains("base"), "{text}");
    assert_eq!(load(&text).unwrap(), dialect);
}

// D-3.7: what reads in one step reads the same in two.

#[test]
fn one_step_and_two_steps_agree() {
    let complete = toml::to_string(&common()).unwrap();
    let built_in = common_text();
    let of_0_3 = "id = \"old-shop\"\nlabel = \"Old\"\n";
    for (text, base) in [
        (complete.as_str(), None),
        (built_in.as_str(), Some("fanuc-mill")),
        (of_0_3, None),
    ] {
        let two = file(text);
        assert_eq!(two.base(), base, "{text}");
        assert_eq!(two.into_dialect().unwrap(), load(text).unwrap(), "{text}");
    }
    // A built-in base may be given, when it is the built-in dialect.
    assert_eq!(
        file(&built_in).based_on(&Dialect::fanuc_mill()).unwrap(),
        common()
    );
}

#[test]
fn the_first_step_checks_the_keys_and_their_types() {
    for text in [
        "format = 2\nnmae = \"shop\"\n",
        "format = 2\nname = \"shop\"\nbase = \"shop-common\"\nbase_revision = \"4\"\n",
        "format = 2\nname = 7\n",
    ] {
        assert!(toml::from_str::<DialectFile>(text).is_err(), "{text}");
    }
    // The others come in the second: here the format.
    let later = file("format = 3\nname = \"shop\"\n");
    assert_eq!(later.base(), None);
    assert_error(later.into_dialect(), &["format 3", "newer"]);
}

// Section 4: refused.

#[test]
fn a_base_of_ones_own_is_read_in_two_steps() {
    let message = load(MACHINE).unwrap_err().message().to_owned();
    for needle in ["shop-common", "not a built-in dialect", "DialectFile"] {
        assert!(message.contains(needle), "{message}");
    }
    assert_error(file(MACHINE).into_dialect(), &["shop-common", "based_on"]);
}

#[test]
fn the_given_base_is_the_one_the_file_names() {
    let other = Dialect::new("shop-other").unwrap();
    assert_error(
        file(MACHINE).based_on(&other),
        &["shop-other", "shop-common"],
    );
    // A file that names no base is given none.
    let complete = toml::to_string(&common()).unwrap();
    assert_error(file(&complete).based_on(&common()), &["base"]);
    assert_error(
        file("id = \"old-shop\"\n").based_on(&common()),
        &["0.3", "base"],
    );
    // A built-in name is the built-in dialect, at its revision.
    let changed = Dialect::fanuc_mill().with_semicolon_comments(false);
    assert_error(
        file(&common_text()).based_on(&changed),
        &["fanuc-mill", "built-in"],
    );
    let old = common_text().replace(
        &format!("base_revision = {}", fanuc_revision()),
        "base_revision = 1",
    );
    assert_error(
        file(&old).based_on(&Dialect::fanuc_mill()),
        &["base_revision", "changelog"],
    );
}

#[test]
fn a_base_of_ones_own_has_no_revision() {
    let text = "format = 2\nname = \"vmc-3\"\nbase = \"shop-common\"\nbase_revision = 1\n";
    assert_error(
        file(text).based_on(&common()),
        &["base_revision", "shop-common", "built-in"],
    );
}

#[test]
fn the_base_is_a_valid_name() {
    let text = "format = 2\nname = \"vmc-3\"\nbase = \"Shop Common\"\n";
    let message = load(text).unwrap_err().message().to_owned();
    assert!(
        message.contains("base") && message.contains("a-z"),
        "{message}"
    );
    assert_error(file(text).into_dialect(), &["base", "a-z"]);
}

#[test]
fn code_conflicts_name_the_base_of_ones_own() {
    let text = "format = 2\nname = \"vmc-3\"\nbase = \"shop-common\"\n\n[add.M]\n\"88\" = {}\n";
    assert_error(
        file(text).based_on(&common()),
        &["M88", "shop-common", "replace"],
    );
    let text = "format = 2\nname = \"vmc-3\"\nbase = \"shop-common\"\n\n[remove]\nM = [\"87\"]\n";
    assert_error(file(text).based_on(&common()), &["M87", "shop-common"]);
}

#[test]
fn the_error_is_an_error() {
    let error = file(MACHINE).into_dialect().unwrap_err();
    let shown: &dyn std::error::Error = &error;
    assert_eq!(shown.to_string(), error.to_string());
    assert!(format!("{error:?}").contains("shop-common"));
}
