//! nctab's machine profiles read into dialects (dialect specification,
//! section 6).
#![cfg(feature = "serde")]

use nclex::dialect::nctab::Profile;
use nclex::dialect::{Dialect, WordRole};
use nclex::modal::{Distance, Effect, FeedMode, Plane, Units};
use nclex::number::Decimal;

fn read(text: &str) -> Result<Profile, toml::de::Error> {
    toml::from_str(text)
}

fn dialect(text: &str) -> Dialect {
    read(text).unwrap().into_dialect()
}

fn refused(text: &str) -> String {
    match read(text) {
        Ok(profile) => panic!("{text:?} was read as {:?}", profile.dialect()),
        Err(error) => error.message().to_owned(),
    }
}

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn profile_text(name: &str) -> String {
    let path = format!(
        "{}/tests/data/nctab-profiles/{name}.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

/// The effects of every code, as `(address, code, effect)`.
fn effects(dialect: &Dialect) -> Vec<(char, Decimal, Effect)> {
    dialect
        .codes()
        .flat_map(|(address, code, entry)| {
            entry
                .effects()
                .iter()
                .map(move |effect| (address, code, effect))
        })
        .collect()
}

/// The number of known codes of an address.
fn known(dialect: &Dialect, address: char) -> usize {
    dialect.codes().filter(|&(a, _, _)| a == address).count()
}

const MINIMAL: &str = "id = \"shop\"\nlabel = \"Shop\"\n";

// D-6.4: the profiles of nctab 0.2.1, field by field.

struct Expected {
    name: &'static str,
    label: &'static str,
    paren_comments: bool,
    axes: &'static str,
    /// Whether `M6` changes tools.
    tool_change: bool,
    /// The profile's `units`.
    units: Units,
    g_codes: usize,
    m_codes: usize,
}

const PROFILES: [Expected; 5] = [
    Expected {
        name: "fanuc-mill",
        label: "Fanuc ISO milling",
        paren_comments: true,
        axes: "XYZABC",
        tool_change: true,
        units: Units::Millimetre,
        g_codes: 59,
        m_codes: 14,
    },
    Expected {
        name: "fanuc-turn",
        label: "Fanuc ISO turning",
        paren_comments: true,
        axes: "XYZBCUW",
        tool_change: false,
        units: Units::Millimetre,
        g_codes: 56,
        m_codes: 17,
    },
    Expected {
        name: "haas-mill",
        label: "Haas milling (Fanuc-compatible ISO)",
        paren_comments: true,
        axes: "XYZABC",
        tool_change: true,
        units: Units::Inch,
        g_codes: 66,
        m_codes: 29,
    },
    Expected {
        name: "siemens-iso",
        label: "Siemens SINUMERIK (ISO dialect)",
        paren_comments: false,
        axes: "XYZABC",
        tool_change: true,
        units: Units::Millimetre,
        g_codes: 61,
        m_codes: 15,
    },
    Expected {
        name: "generic-iso",
        label: "Generic ISO 6983 G-code",
        paren_comments: true,
        axes: "XYZABCUVW",
        tool_change: true,
        units: Units::Millimetre,
        g_codes: 37,
        m_codes: 12,
    },
];

/// The effects and codes of the profile of a built-in dialect whose data is
/// nctab's (D-5.1) are those of the built-in dialect, but for the length
/// compensation codes, which the adapter makes known in every profile, and
/// for the effects of the axis-words and speed groups, which nctab has not
/// (M-1.1) and the built-in dialects take from their sources, with the codes
/// `G54.1`, `G96` and `G97` that `fanuc-mill` knows from them.
fn assert_same_codes_as_built_in(dialect: &Dialect) {
    let name = dialect.name();
    let built_in = Dialect::built_in(name).unwrap();
    let length = |address: char, code: Decimal| {
        address == 'G'
            && ["43", "44", "49"].map(dec).contains(&code)
            && built_in.code(address, code).is_none()
    };
    let ours: Vec<_> = effects(dialect)
        .into_iter()
        .filter(|&(address, code, _)| !length(address, code))
        .collect();
    let theirs: Vec<_> = effects(&built_in)
        .into_iter()
        .filter(|&(_, _, effect)| {
            !matches!(
                effect,
                Effect::NoMove
                    | Effect::Call
                    | Effect::SetPosition
                    | Effect::SpeedMode(_)
                    | Effect::SpeedLimit
            )
        })
        .collect();
    assert_eq!(ours, theirs, "{name}: effects");
    let codes: Vec<_> = dialect
        .codes()
        .map(|(a, c, _)| (a, c))
        .filter(|&(a, c)| !length(a, c))
        .collect();
    let sourced = |address: char, code: Decimal| {
        let new = ["54.1", "96", "97"].map(dec);
        name == "fanuc-mill" && address == 'G' && new.contains(&code)
    };
    let built: Vec<_> = built_in
        .codes()
        .map(|(a, c, _)| (a, c))
        .filter(|&(a, c)| !sourced(a, c))
        .collect();
    assert_eq!(codes, built, "{name}: codes");
}

#[test]
fn nctab_profiles_read_as_specified() {
    for expected in &PROFILES {
        let text = profile_text(expected.name);
        let profile = read(&text).unwrap();
        assert_eq!(profile.label(), expected.label);
        let dialect = profile.dialect();
        let name = expected.name;
        assert_eq!(dialect.name(), name);
        assert!(dialect.semicolon_comments(), "{name}");
        assert_eq!(dialect.paren_comments(), expected.paren_comments, "{name}");
        assert_eq!(dialect.program_delimiters().collect::<String>(), "%");
        assert_eq!(dialect.skip_mark(), Some('/'));
        assert_eq!(dialect.block_address(), 'N');
        assert_eq!(dialect.axes().collect::<String>(), expected.axes, "{name}");
        let words: String = WordRole::ALL
            .iter()
            .map(|&r| dialect.address(r).unwrap_or('-'))
            .collect();
        assert_eq!(words, "TDHFS", "{name}");
        assert!(!dialect.absolute_arc_centres());
        // The tolerances of the built-in dialects (D-6.2).
        for units in [Units::Millimetre, Units::Inch] {
            let generic = Dialect::generic_iso();
            assert_eq!(dialect.arc_tolerance(units), generic.arc_tolerance(units));
            assert_eq!(
                dialect.radius_tolerance(units),
                generic.radius_tolerance(units)
            );
        }
        assert_eq!(dialect.arc_tolerance(Units::Inch).to_string(), "0.0002");
        assert_eq!(dialect.radius_tolerance(Units::Inch).to_string(), "0.0003");
        assert_eq!(
            dialect.effects('M', 6).contains(Effect::ToolChange),
            expected.tool_change,
            "{name}"
        );
        assert_eq!(dialect.default_units(), expected.units, "{name}");
        assert_eq!(dialect.default_plane(), Plane::XY, "{name}");
        assert!(dialect.has_complete_table('G') && dialect.has_complete_table('M'));
        assert_eq!(known(dialect, 'G'), expected.g_codes, "{name}: G codes");
        assert_eq!(known(dialect, 'M'), expected.m_codes, "{name}: M codes");
        // The effects are those of the built-in dialects (M-1.1), and the
        // codes those of the built-in dialect, with nctab's descriptions; but
        // the adapter makes the length compensation codes known in every
        // profile, as nctab reads them by number, where the built-in dialect
        // gives them effects only if its data knows them. `generic-iso`, and
        // the `M` codes of `haas-mill`, follow their sources from their
        // revisions 5 (D-5.1), and their profiles keep the effects of M-1.1,
        // those of `fanuc-mill`'s profile. So do the `G` codes of
        // `fanuc-turn`, which follows FANUC's G code system A from its
        // revision 5; its `M` codes are still nctab's.
        if name == "generic-iso" || name == "haas-mill" {
            let fanuc = read(&profile_text("fanuc-mill")).unwrap().into_dialect();
            assert_eq!(effects(dialect), effects(&fanuc), "{name}: effects");
        } else if name == "fanuc-turn" {
            let fanuc = read(&profile_text("fanuc-mill")).unwrap().into_dialect();
            let of = |dialect: &Dialect, wanted: char| -> Vec<_> {
                effects(dialect)
                    .into_iter()
                    .filter(|&(address, ..)| address == wanted)
                    .collect()
            };
            assert_eq!(of(dialect, 'G'), of(&fanuc, 'G'), "{name}: G effects");
            assert_eq!(
                of(dialect, 'M'),
                of(&Dialect::fanuc_turn(), 'M'),
                "{name}: M effects"
            );
            // The adapter gives no incremental address, and feed per minute
            // at the start, as nctab has (D-6.2).
            assert_eq!(dialect.incremental_addresses().count(), 0);
            assert_eq!(dialect.default_feed_mode(), FeedMode::PerMinute);
        } else {
            assert_same_codes_as_built_in(dialect);
        }
        let raw: toml::Table = toml::from_str(&text).unwrap();
        for (table, address) in [("gcodes", 'G'), ("mcodes", 'M')] {
            for (key, description) in raw[table].as_table().unwrap() {
                let code = dec(&key[1..]);
                let entry = dialect.code(address, code).unwrap();
                assert_eq!(entry.description(), description.as_str(), "{name}: {key}");
            }
        }
    }
}

#[test]
fn a_profile_becomes_a_dialect() {
    let profile = read(&profile_text("fanuc-mill")).unwrap();
    let dialect = profile.dialect().clone();
    assert_eq!(Dialect::from(profile), dialect);
}

// D-6.1: nctab's loader: `id` and `label` required, defaults, unknown keys.

#[test]
fn id_and_label_are_required() {
    assert!(refused("label = \"Shop\"").contains("id"));
    assert!(refused("id = \"shop\"").contains("label"));
    assert_eq!(dialect(MINIMAL).name(), "shop");
}

#[test]
fn unknown_keys_are_refused() {
    let message = refused(&format!("{MINIMAL}arc_tolerance = \"0.01\""));
    assert!(message.contains("arc_tolerance"), "{message}");
    let message = refused(&format!("{MINIMAL}format = 2"));
    assert!(message.contains("format"), "{message}");
}

#[test]
fn keys_default_as_in_nctab() {
    let shop = dialect(MINIMAL);
    assert!(shop.semicolon_comments() && shop.paren_comments());
    assert_eq!(shop.program_delimiters().collect::<String>(), "%");
    assert_eq!(shop.skip_mark(), Some('/'));
    assert_eq!(shop.block_address(), 'N');
    assert_eq!(shop.axes().collect::<String>(), "XYZABC");
    let words: String = WordRole::ALL
        .iter()
        .map(|&r| shop.address(r).unwrap_or('-'))
        .collect();
    assert_eq!(words, "TDHFS");
    assert!(!shop.absolute_arc_centres());
    assert!(shop.effects('M', 6).contains(Effect::ToolChange));
    // Empty nctab tables: no complete table.
    assert!(!shop.has_complete_table('G') && !shop.has_complete_table('M'));
    // Known: the codes of M-1.1, `M6` for the tool change.
    assert_eq!(known(&shop, 'G'), 35);
    assert_eq!(known(&shop, 'M'), 10);
    assert!(shop.effects('G', 18).contains(Effect::Plane(Plane::ZX)));
    assert!(
        shop.effects('G', 91)
            .contains(Effect::Distance(Distance::Incremental))
    );
    assert!(shop.code('M', dec("6")).is_some());
}

#[test]
fn keys_nclex_does_not_use_are_read() {
    let text = format!(
        "{MINIMAL}max_block_number = 9999\narc_ijk = false\narc_r = false\n\
         diameter_mode = true\ncase = \"lower\"\ndecimal_sep = \",\"\n\
         digits = 4\n"
    );
    assert_eq!(dialect(&text), dialect(MINIMAL));
    for (key, bad) in [("case", "\"mixed\""), ("units", "\"cm\"")] {
        let message = refused(&format!("{MINIMAL}{key} = {bad}"));
        assert!(!message.is_empty(), "{key}");
    }
}

// D-6.2: mapping.

#[test]
fn a_built_in_name_is_accepted_and_other_names_follow_d_1_2() {
    let fanuc = dialect("id = \"fanuc-mill\"\nlabel = \"Mine\"\n");
    assert_eq!(fanuc.name(), "fanuc-mill");
    for id in ["Shop", "my mill", "", "1-mill"] {
        let message = refused(&format!("id = {id:?}\nlabel = \"x\"\n"));
        assert!(message.contains("id"), "{id:?}: {message}");
    }
}

#[test]
fn single_letters_are_read_in_upper_case() {
    let shop = dialect(&format!("{MINIMAL}axes = [\"x\", \"z\", \"c\"]\n"));
    assert_eq!(shop.axes().collect::<String>(), "XZC");
}

#[test]
fn codes_are_read_by_value_with_their_description() {
    let shop = dialect(&format!(
        "{MINIMAL}[gcodes]\nG04 = \"Dwell\"\n\"G54.1\" = \"Extra offsets\"\nG65 = \"\"\n\
         [mcodes]\nM00 = \"Stop\"\n"
    ));
    assert_eq!(
        shop.code('G', dec("4")).unwrap().description(),
        Some("Dwell")
    );
    let extra = shop.code('G', dec("54.1")).unwrap();
    assert_eq!(extra.description(), Some("Extra offsets"));
    assert_eq!(shop.code('G', dec("65")).unwrap().description(), None);
    assert_eq!(
        shop.code('M', dec("0")).unwrap().description(),
        Some("Stop")
    );
    assert!(shop.has_complete_table('G') && shop.has_complete_table('M'));
    // The codes of M-1.1 with their effects, as in nctab's state walk.
    assert!(
        shop.effects('G', 1)
            .contains(Effect::Motion(nclex::modal::Motion::Linear))
    );
    assert_eq!(shop.code('G', dec("1")).unwrap().description(), None);
}

#[test]
fn an_m_code_table_alone_is_complete_alone() {
    let shop = dialect(&format!("{MINIMAL}[mcodes]\nM00 = \"Stop\"\n"));
    assert!(!shop.has_complete_table('G'));
    assert!(shop.has_complete_table('M'));
}

#[test]
fn bad_code_keys_are_refused() {
    for (table, key) in [
        ("gcodes", "M03"),
        ("mcodes", "G01"),
        ("gcodes", "G"),
        ("gcodes", "G1A"),
        ("gcodes", "G-1"),
        ("gcodes", "X1"),
    ] {
        let message = refused(&format!("{MINIMAL}[{table}]\n\"{key}\" = \"x\"\n"));
        assert!(message.contains(key), "{key}: {message}");
    }
    let message = refused(&format!("{MINIMAL}[gcodes]\nG1 = \"a\"\nG01 = \"b\"\n"));
    assert!(
        message.contains("G1") && message.contains("G01"),
        "{message}"
    );
}

#[test]
fn state_keys_give_effects_and_make_their_codes_known() {
    let shop = dialect(&format!(
        "{MINIMAL}absolute = \"G190\"\nincremental = \"\"\n\
         planes = {{ G17 = \"XY\", G170 = \"yz\" }}\n[gcodes]\nG04 = \"Dwell\"\n"
    ));
    assert!(
        shop.effects('G', 190)
            .contains(Effect::Distance(Distance::Absolute))
    );
    assert!(shop.effects('G', 170).contains(Effect::Plane(Plane::YZ)));
    assert!(shop.effects('G', 90).is_empty());
    assert!(shop.effects('G', 91).is_empty());
    assert!(shop.code('G', dec("18")).is_none());
    assert!(shop.code('G', dec("190")).is_some());
    for (key, value) in [
        ("absolute", "\"X90\""),
        ("planes", "{ G17 = \"XQ\" }"),
        ("planes", "{ M17 = \"XY\" }"),
    ] {
        let message = refused(&format!("{MINIMAL}{key} = {value}\n"));
        assert!(message.contains(key), "{key}: {message}");
    }
}

#[test]
fn every_profile_gets_the_effects_nctab_reads_by_number() {
    use nclex::modal::LengthCompensation;

    for expected in &PROFILES {
        let profile = read(&profile_text(expected.name)).unwrap();
        let dialect = profile.dialect();
        let name = expected.name;
        for code in [2, 30] {
            assert!(
                dialect.effects('M', code).contains(Effect::ProgramEnd),
                "{name}: M{code}"
            );
        }
        for (code, mode) in [
            (43, LengthCompensation::Positive),
            (44, LengthCompensation::Negative),
            (49, LengthCompensation::Off),
        ] {
            assert!(
                dialect
                    .effects('G', code)
                    .contains(Effect::LengthCompensation(mode)),
                "{name}: G{code}"
            );
        }
    }
}

#[test]
fn the_tool_change_comes_from_the_patterns() {
    let lathe = dialect(&format!("{MINIMAL}toolchange_patterns = [\"T{{num}}\"]\n"));
    assert!(lathe.code('M', dec("6")).is_none());
    assert!(
        lathe
            .codes()
            .all(|(_, _, entry)| !entry.effects().contains(Effect::ToolChange))
    );
    let mill = dialect(&format!(
        "{MINIMAL}toolchange_patterns = [\"t{{num}}m06\"]\n"
    ));
    assert_eq!(
        mill.effects('M', 6).iter().collect::<Vec<_>>(),
        [Effect::ToolChange]
    );
}

#[test]
fn inconsistent_profiles_are_refused() {
    // D-2.1: the feed address is an axis.
    let message = refused(&format!("{MINIMAL}feed = \"X\"\n"));
    assert!(message.contains("feed"), "{message}");
    // One code cannot be absolute and incremental.
    let message = refused(&format!("{MINIMAL}incremental = \"G90\"\n"));
    assert!(message.contains("incremental"), "{message}");
}

#[test]
fn units_are_the_default_units() {
    assert_eq!(dialect(MINIMAL).default_units(), Units::Millimetre);
    let inch = dialect(&format!("{MINIMAL}units = \"inch\"\n"));
    assert_eq!(inch.default_units(), Units::Inch);
    assert_eq!(inch, dialect(MINIMAL).with_default_units(Units::Inch));
}

#[test]
fn the_default_plane_is_that_of_g17_in_planes() {
    assert_eq!(dialect(MINIMAL).default_plane(), Plane::XY);
    let zx = dialect(&format!(
        "{MINIMAL}planes = {{ G17 = \"ZX\", G18 = \"XY\" }}\n"
    ));
    assert_eq!(zx.default_plane(), Plane::ZX);
    let none = dialect(&format!("{MINIMAL}planes = {{ G18 = \"ZX\" }}\n"));
    assert_eq!(none.default_plane(), Plane::XY);
}
