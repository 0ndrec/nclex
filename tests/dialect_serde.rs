//! Dialect files without `format` (dialect specification, D-3.6): the files
//! of nclex 0.3 and nctab's profiles are refused, with a message that says
//! where each is read.
#![cfg(feature = "serde")]

use nclex::dialect::Dialect;
use nclex::dialect::nctab::Profile;

fn load(text: &str) -> Result<Dialect, toml::de::Error> {
    toml::from_str(text)
}

fn profile_text(name: &str) -> String {
    let path = format!(
        "{}/tests/data/nctab-profiles/{name}.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

/// Asserts that `text` is refused as a file without `format`.
fn assert_without_format(text: &str) {
    let error = load(text).unwrap_err();
    let message = error.message();
    assert!(
        message.contains("missing key `format`"),
        "{text}: {message}"
    );
    assert!(message.contains("format = 2"), "{text}: {message}");
    assert!(message.contains("nclex 0.6"), "{text}: {message}");
    assert!(message.contains("dialect::nctab"), "{text}: {message}");
}

#[test]
fn a_file_of_0_3_is_refused() {
    for text in [
        "id = \"shop\"",
        "id = \"shop\"\naxes = [\"X\", \"Y\", \"Z\", \"B\"]\narc_tolerance = 0.005",
    ] {
        assert_without_format(text);
    }
}

#[test]
fn a_profile_of_nctab_is_refused_and_read_by_the_adapter() {
    for name in Dialect::BUILT_IN {
        let text = profile_text(name);
        assert_without_format(&text);
        assert!(toml::from_str::<Profile>(&text).is_ok(), "{name}");
    }
}

#[test]
fn a_file_of_format_2_without_its_first_line_is_refused() {
    for key in [
        "name = \"shop\"",
        "name = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 5",
        "codes = {}",
        "words = {}",
    ] {
        assert_without_format(key);
    }
}
