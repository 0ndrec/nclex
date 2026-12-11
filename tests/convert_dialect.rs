//! The `convert_dialect` example (dialect specification, D-8.1): it converts
//! one dialect file to format 2, next to the original.
#![cfg(feature = "serde")]

use std::fs;
use std::path::{Path, PathBuf};

use nclex::dialect::Dialect;

#[allow(dead_code, reason = "the example's `main` is not called here")]
#[path = "../examples/convert_dialect.rs"]
mod example;

/// A new, empty directory for one test.
fn directory(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("nclex-convert-{}-{test}", std::process::id()));
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    path
}

fn write(directory: &Path, name: &str, text: &str) -> PathBuf {
    let path = directory.join(name);
    fs::write(&path, text).unwrap();
    path
}

fn read(path: &Path) -> Dialect {
    toml::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

const SHOP_0_3: &str = r#"id = "shop"
axes = ["X", "Y", "Z", "B"]
tool_word = "T"
arc_tolerance = 0.005
"#;

#[test]
fn a_file_of_0_3_is_written_in_format_2_next_to_it() {
    let dir = directory("0-3");
    let original = write(&dir, "shop.toml", SHOP_0_3);
    let written = example::convert(&original).unwrap();
    assert_eq!(written, dir.join("shop.format2.toml"));
    let text = fs::read_to_string(&written).unwrap();
    assert!(text.starts_with("format = 2\nname = \"shop\"\n"), "{text}");
    assert_eq!(read(&written), read(&original));
    assert_eq!(fs::read_to_string(&original).unwrap(), SHOP_0_3);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_based_file_is_frozen_in_the_complete_form() {
    let dir = directory("based");
    let original = write(
        &dir,
        "vmc.toml",
        "format = 2\nname = \"shop-vmc\"\nbase = \"fanuc-mill\"\nbase_revision = 4\n",
    );
    let written = example::convert(&original).unwrap();
    let text = fs::read_to_string(&written).unwrap();
    assert!(!text.contains("base"), "{text}");
    assert!(
        text.contains("[codes.G]") || text.contains("[codes.G."),
        "{text}"
    );
    assert_eq!(read(&written), read(&original));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_existing_file_is_never_overwritten() {
    let dir = directory("exists");
    let original = write(&dir, "shop.toml", SHOP_0_3);
    let existing = write(&dir, "shop.format2.toml", "keep me\n");
    let error = example::convert(&original).unwrap_err();
    assert!(error.contains("shop.format2.toml"), "{error}");
    assert!(error.contains("exists"), "{error}");
    assert_eq!(fs::read_to_string(existing).unwrap(), "keep me\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_dialect_whose_name_a_file_cannot_take_is_not_written() {
    for (test, id) in [("invalid", "My Mill"), ("built-in", "fanuc-mill")] {
        let dir = directory(test);
        let original = write(&dir, "mill.toml", &format!("id = \"{id}\"\n"));
        let error = example::convert(&original).unwrap_err();
        assert!(error.contains("name"), "{id}: {error}");
        assert!(error.contains("id"), "{id}: {error}");
        assert!(!dir.join("mill.format2.toml").exists(), "{id}");
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_file_that_does_not_load_is_reported_and_nothing_is_written() {
    let dir = directory("bad");
    let original = write(&dir, "bad.toml", "id = \"shop\"\ncolour = \"red\"\n");
    let error = example::convert(&original).unwrap_err();
    assert!(error.contains("bad.toml"), "{error}");
    assert!(error.contains("colour"), "{error}");
    assert!(!dir.join("bad.format2.toml").exists());
    let missing = example::convert(&dir.join("missing.toml")).unwrap_err();
    assert!(missing.contains("missing.toml"), "{missing}");
    fs::remove_dir_all(dir).unwrap();
}
