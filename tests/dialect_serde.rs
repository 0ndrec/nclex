//! Dialects in files (feature `serde`), compatible with nctab profiles.
#![cfg(feature = "serde")]

use nclex::dialect::{Dialect, WordRole};
use nclex::modal::{Distance, Effect, Plane};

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
fn files_of_a_later_format_are_refused() {
    // State specification M-1.4: format 2 is read from nclex 0.4.
    for text in [
        "format = 2
name = \"shop\"",
        "format = 2
id = \"shop\"",
        "format = \"anything\"
id = \"shop\"",
    ] {
        let error = load(text).unwrap_err();
        assert!(error.message().contains("`format`"), "{error}");
        assert!(error.message().contains("0.4"), "{error}");
    }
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
fn every_modal_field_can_be_set() {
    // State specification M-1.4.
    let text = r#"
        id = "shop"
        tool_word = "q"
        radius_comp = "E"
        length_comp = "L"
        feed = "f"
        spindle = "R"
        absolute = "G900"
        incremental = "g901"
        arc_center_absolute = true
        planes = { G17 = "XY", G170 = "YZ" }
    "#;
    let expected = Dialect::new("shop")
        .with_address(WordRole::Tool, 'Q')
        .and_then(|d| d.with_address(WordRole::RadiusOffset, 'E'))
        .and_then(|d| d.with_address(WordRole::LengthOffset, 'L'))
        .and_then(|d| d.with_address(WordRole::Feed, 'F'))
        .and_then(|d| d.with_address(WordRole::Speed, 'R'))
        .and_then(|d| d.with_effect('G', 18, None))
        .and_then(|d| d.with_effect('G', 19, None))
        .and_then(|d| d.with_effect('G', 170, Some(Effect::Plane(Plane::YZ))))
        .and_then(|d| d.with_effect('G', 90, None))
        .and_then(|d| d.with_effect('G', 91, None))
        .and_then(|d| d.with_effect('G', 900, Some(Effect::Distance(Distance::Absolute))))
        .and_then(|d| d.with_effect('G', 901, Some(Effect::Distance(Distance::Incremental))))
        .unwrap()
        .with_absolute_arc_centres(true);
    assert_eq!(load(text).unwrap(), expected);
}

#[test]
fn a_distance_mode_can_be_left_without_a_code() {
    let dialect = load(
        r#"id = "shop"
        incremental = """#,
    )
    .unwrap();
    assert_eq!(dialect.effect('G', 91), None);
    assert_eq!(
        dialect.effect('G', 90),
        Some(Effect::Distance(Distance::Absolute))
    );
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
            "address",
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
        (
            r#"id = "x"
            tool_word = "TT""#,
            "one character",
        ),
        (
            r#"id = "x"
            feed = "1""#,
            "address",
        ),
        (
            r#"id = "x"
            planes = { G17 = "XZ" }"#,
            "plane",
        ),
        (
            r#"id = "x"
            planes = { M17 = "XY" }"#,
            "G code",
        ),
        (
            r#"id = "x"
            absolute = "G90.1""#,
            "G code",
        ),
        (
            r#"id = "x"
            incremental = "G99999""#,
            "G code",
        ),
        (
            r#"id = "x"
            arc_tolerance = -0.001"#,
            "arc_tolerance",
        ),
        (
            r#"id = "x"
            arc_tolerance = "0.0.1""#,
            "arc_tolerance",
        ),
    ] {
        let error = load(text).unwrap_err();
        assert!(error.message().contains(reason), "{text}: {error}");
    }
}

#[test]
fn the_arc_tolerance_is_a_number_or_a_string_of_a_decimal() {
    let tolerance = |text: &str| {
        load(&format!("id = \"x\"\n{text}"))
            .unwrap()
            .arc_tolerance()
            .to_string()
    };
    assert_eq!(tolerance(""), "0.002");
    assert_eq!(tolerance("arc_tolerance = 0.005"), "0.005");
    assert_eq!(tolerance("arc_tolerance = \"0.0001\""), "0.0001");
    assert_eq!(tolerance("arc_tolerance = 0"), "0");
    assert_eq!(tolerance("arc_tolerance = 1e-4"), "0.0001");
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
        .unwrap()
        .with_address(WordRole::Tool, 'E')
        .unwrap()
        .with_effect('G', 18, None)
        .unwrap()
        .with_effect('G', 91, None)
        .unwrap()
        .with_effect('G', 191, Some(Effect::Distance(Distance::Incremental)))
        .unwrap()
        .with_absolute_arc_centres(true)
        .with_arc_tolerance("0.0125".parse().unwrap())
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
        concat!(
            "id = \"siemens-iso\"\n",
            "comment = [\";\"]\n",
            "program_delimiters = [\"%\"]\n",
            "skip_address = \"/\"\n",
            "block_number = \"N\"\n",
            "axes = [\"X\", \"Y\", \"Z\", \"A\", \"B\", \"C\"]\n",
            "tool_word = \"T\"\n",
            "length_comp = \"H\"\n",
            "radius_comp = \"D\"\n",
            "feed = \"F\"\n",
            "spindle = \"S\"\n",
            "incremental = \"G91\"\n",
            "absolute = \"G90\"\n",
            "arc_center_absolute = false\n",
            "arc_tolerance = \"0.002\"\n",
            "\n",
            "[planes]\n",
            "G17 = \"XY\"\n",
            "G18 = \"ZX\"\n",
            "G19 = \"YZ\"\n",
        )
    );
}
