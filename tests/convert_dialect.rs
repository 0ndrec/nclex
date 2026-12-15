//! The `convert_dialect` example (dialect specification, D-8.1): it writes
//! one dialect file in the complete form of format 2, next to the original.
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

const SHOP: &str = "format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 5\n";

#[test]
fn a_based_file_is_frozen_in_the_complete_form() {
    let dir = directory("based");
    let original = write(
        &dir,
        "vmc.toml",
        "format = 2\nname = \"shop-vmc\"\nbase = \"fanuc-mill\"\nbase_revision = 5\n",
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
    let original = write(&dir, "shop.toml", SHOP);
    let existing = write(&dir, "shop.format2.toml", "keep me\n");
    let error = example::convert(&original).unwrap_err();
    assert!(error.contains("shop.format2.toml"), "{error}");
    assert!(error.contains("exists"), "{error}");
    assert_eq!(fs::read_to_string(existing).unwrap(), "keep me\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_file_without_format_is_not_converted() {
    let dir = directory("0-3");
    let text = "id = \"shop\"\naxes = [\"X\", \"Y\", \"Z\", \"B\"]\narc_tolerance = 0.005\n";
    let original = write(&dir, "shop.toml", text);
    let error = example::convert(&original).unwrap_err();
    assert!(error.contains("format = 2"), "{error}");
    assert!(error.contains("nclex 0.6"), "{error}");
    assert!(!dir.join("shop.format2.toml").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_file_that_does_not_load_is_reported_and_nothing_is_written() {
    let dir = directory("bad");
    let original = write(&dir, "bad.toml", &format!("{SHOP}colour = \"red\"\n"));
    let error = example::convert(&original).unwrap_err();
    assert!(error.contains("bad.toml"), "{error}");
    assert!(error.contains("colour"), "{error}");
    assert!(!dir.join("bad.format2.toml").exists());
    let missing = example::convert(&dir.join("missing.toml")).unwrap_err();
    assert!(missing.contains("missing.toml"), "{missing}");
    fs::remove_dir_all(dir).unwrap();
}
