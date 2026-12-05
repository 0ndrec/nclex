//! Dialects in files (feature `serde`), compatible with nctab profiles.
#![cfg(feature = "serde")]

use nclex::dialect::Dialect;

fn load(text: &str) -> Result<Dialect, toml::de::Error> {
    toml::from_str(text)
}

#[test]
fn nctab_profiles_load_as_the_built_in_dialects() {
    for name in Dialect::BUILT_IN {
        let path = format!(
            "{}/tests/data/nctab-profiles/{name}.toml",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            load(&text).unwrap(),
            Dialect::built_in(name).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn only_the_id_is_required() {
    assert_eq!(load(r#"id = "shop""#).unwrap(), Dialect::new("shop"));
    let error = load(r#"comment = [";"]"#).unwrap_err();
    assert!(error.message().contains("id"), "{error}");
}

#[test]
fn every_lexical_field_can_be_set() {
    let text = r#"
        id = "shop"
        comment = [";"]
        program_delimiters = ["%", "$"]
        skip_address = ""
        block_number = "n"
        axes = ["x", "Z"]
        arc_r = true        # unknown keys are left to other tools
    "#;
    let expected = Dialect::new("shop")
        .with_paren_comments(false)
        .with_skip_mark(None)
        .unwrap()
        .with_program_delimiters(['%', '$'])
        .unwrap()
        .with_block_address('N')
        .unwrap()
        .with_axes(['X', 'Z'])
        .unwrap();
    assert_eq!(load(text).unwrap(), expected);
}

#[test]
fn a_delimiter_may_reuse_the_default_skip_mark_when_skip_is_off() {
    let text = r#"
        id = "odd"
        program_delimiters = ["/"]
        skip_address = ""
    "#;
    let dialect = load(text).unwrap();
    assert!(dialect.is_program_delimiter('/'));
    assert_eq!(dialect.skip_mark(), None);
}

#[test]
fn invalid_values_are_rejected_with_a_reason() {
    for (text, reason) in [
        (
            r#"id = "x"
            comment = ["//"]"#,
            "comment",
        ),
        (
            r##"id = "x"
            skip_address = "#""##,
            "skip mark",
        ),
        (
            r#"id = "x"
            skip_address = "//""#,
            "one character",
        ),
        (
            r#"id = "x"
            program_delimiters = ["%%"]"#,
            "one character",
        ),
        (
            r#"id = "x"
            block_number = "1""#,
            "block-number address",
        ),
        (
            r#"id = "x"
            program_delimiters = ["/"]"#,
            "both the skip mark and a program delimiter",
        ),
        (
            r#"id = "x"
            axes = ["XY"]"#,
            "one character",
        ),
        (
            r#"id = "x"
            axes = ["1"]"#,
            "axis",
        ),
    ] {
        let error = load(text).unwrap_err();
        assert!(error.message().contains(reason), "{text}: {error}");
    }
}

#[test]
fn dialects_round_trip_through_toml() {
    let custom = Dialect::new("shop")
        .with_semicolon_comments(false)
        .with_program_delimiters(['$'])
        .unwrap()
        .with_skip_mark(None)
        .unwrap()
        .with_axes(['Z', 'q'])
        .unwrap();
    for dialect in Dialect::BUILT_IN
        .iter()
        .filter_map(|name| Dialect::built_in(name))
        .chain([custom])
    {
        let text = toml::to_string(&dialect).unwrap();
        assert_eq!(load(&text).unwrap(), dialect, "{text}");
    }
}

#[test]
fn files_use_the_nctab_field_names() {
    let text = toml::to_string(&Dialect::siemens_iso()).unwrap();
    assert_eq!(
        text,
        "id = \"siemens-iso\"\ncomment = [\";\"]\nprogram_delimiters = [\"%\"]\nskip_address = \"/\"\nblock_number = \"N\"\naxes = [\"X\", \"Y\", \"Z\", \"A\", \"B\", \"C\"]\n"
    );
}
