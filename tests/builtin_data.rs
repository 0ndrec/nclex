//! The data of the built-in dialects (dialect specification, section 5).
//!
//! Each built-in dialect is defined by `data/dialects/<name>.toml`. The
//! tables in `src/dialect/builtin.rs` are generated from those files by
//! `generated_tables_are_current`; run it with `NCLEX_BLESS=1` to rewrite them.
#![cfg(feature = "serde")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::num::NonZeroU8;
use std::path::PathBuf;

use nclex::dialect::{Dialect, WordRole};
use nclex::modal::{
    Compensation, Distance, Effect, FeedMode, LengthCompensation, Motion, Plane, SpeedMode,
    Spindle, Units,
};
use nclex::number::Decimal;
use serde::Deserialize;

/// The codes without a source (D-5.2), from nctab's profiles: a debt that only
/// goes down. Lower it when research gives a code its source; never raise it.
const UNSOURCED: usize = 209;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DataFile {
    format: u32,
    revision: u32,
    name: String,
    comment: Vec<String>,
    program_delimiters: Vec<String>,
    block_skip: String,
    block_number: String,
    axes: Vec<String>,
    arc_centres: String,
    arc_tolerance_mm: String,
    arc_tolerance_inch: String,
    radius_tolerance_mm: String,
    radius_tolerance_inch: String,
    default_units: String,
    default_plane: String,
    complete_codes: Vec<String>,
    /// The M codes per block (D-1.5), 0 or absent for no limit, and the
    /// source of a limit (D-5.2).
    #[serde(default)]
    max_m_codes: u8,
    #[serde(default)]
    max_m_codes_source: Option<String>,
    /// The default feed mode, per minute when absent, and the source of
    /// another (D-5.2).
    #[serde(default)]
    default_feed_mode: Option<String>,
    #[serde(default)]
    default_feed_mode_source: Option<String>,
    /// The incremental addresses by axis (D-1.7), and their source.
    #[serde(default)]
    incremental_addresses: BTreeMap<String, String>,
    #[serde(default)]
    incremental_addresses_source: Option<String>,
    /// The source of a word role without an address (M-1.2, D-5.2).
    #[serde(default)]
    words_source: Option<String>,
    words: Words,
    codes: Codes,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    tool: String,
    radius_offset: String,
    length_offset: String,
    feed: String,
    speed: String,
}

impl Words {
    /// Each role with its address, `""` for none.
    fn roles(&self) -> [(WordRole, &str); 5] {
        [
            (WordRole::Tool, &self.tool),
            (WordRole::RadiusOffset, &self.radius_offset),
            (WordRole::LengthOffset, &self.length_offset),
            (WordRole::Feed, &self.feed),
            (WordRole::Speed, &self.speed),
        ]
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Codes {
    #[serde(rename = "G")]
    g: BTreeMap<String, Entry>,
    #[serde(rename = "M")]
    m: BTreeMap<String, Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    #[serde(default)]
    effects: Vec<String>,
    description: Option<String>,
    source: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    title: String,
    edition: String,
    access: String,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn data_file(name: &str) -> DataFile {
    let path = root().join("data/dialects").join(format!("{name}.toml"));
    let text = std::fs::read_to_string(&path).unwrap();
    toml::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn sources() -> BTreeMap<String, Source> {
    let text = std::fs::read_to_string(root().join("data/sources.toml")).unwrap();
    toml::from_str(&text).unwrap()
}

/// A code with its address, its effects and its description.
type Row = (char, Decimal, Vec<Effect>, Option<String>);

/// The codes of a data file, ordered by address and value.
fn rows(file: &DataFile) -> Vec<Row> {
    let mut rows: Vec<Row> = [('G', &file.codes.g), ('M', &file.codes.m)]
        .into_iter()
        .flat_map(|(address, table)| {
            table.iter().map(move |(key, entry)| {
                let code: Decimal = key.parse().unwrap();
                let effects = entry.effects.iter().map(|e| effect(e, code)).collect();
                (address, code, effects, entry.description.clone())
            })
        })
        .collect();
    rows.sort_by_key(|row| (row.0, row.1));
    rows
}

/// The effect named `name` in D-1.4, for the code `code`.
fn effect(name: &str, code: Decimal) -> Effect {
    match name {
        "rapid" => Effect::Motion(Motion::Rapid),
        "linear" => Effect::Motion(Motion::Linear),
        "arc-cw" => Effect::Motion(Motion::ArcClockwise),
        "arc-ccw" => Effect::Motion(Motion::ArcCounterClockwise),
        "cycle" => Effect::Motion(Motion::Cycle(
            u16::try_from(code.to_i64().unwrap()).unwrap(),
        )),
        "cancel-cycle" => Effect::CancelCycle,
        "plane-xy" => Effect::Plane(Plane::XY),
        "plane-zx" => Effect::Plane(Plane::ZX),
        "plane-yz" => Effect::Plane(Plane::YZ),
        "absolute" => Effect::Distance(Distance::Absolute),
        "incremental" => Effect::Distance(Distance::Incremental),
        "comp-off" => Effect::Compensation(Compensation::Off),
        "comp-left" => Effect::Compensation(Compensation::Left),
        "comp-right" => Effect::Compensation(Compensation::Right),
        "length-comp-off" => Effect::LengthCompensation(LengthCompensation::Off),
        "length-comp-positive" => Effect::LengthCompensation(LengthCompensation::Positive),
        "length-comp-negative" => Effect::LengthCompensation(LengthCompensation::Negative),
        "inch" => Effect::Units(Units::Inch),
        "mm" => Effect::Units(Units::Millimetre),
        "feed-per-minute" => Effect::FeedMode(FeedMode::PerMinute),
        "feed-per-revolution" => Effect::FeedMode(FeedMode::PerRevolution),
        "speed-rpm" => Effect::SpeedMode(SpeedMode::Rpm),
        "speed-surface" => Effect::SpeedMode(SpeedMode::Surface),
        "speed-limit" => Effect::SpeedLimit,
        "reference-return" => Effect::ReferenceReturn,
        "no-move" => Effect::NoMove,
        "call" => Effect::Call,
        "set-position" => Effect::SetPosition,
        "spindle-cw" => Effect::Spindle(Spindle::Clockwise),
        "spindle-ccw" => Effect::Spindle(Spindle::CounterClockwise),
        "spindle-stop" => Effect::Spindle(Spindle::Stopped),
        "coolant-on" => Effect::Coolant(true),
        "coolant-off" => Effect::Coolant(false),
        "tool-change" => Effect::ToolChange,
        "program-end" => Effect::ProgramEnd,
        other => panic!("unknown effect {other:?}"),
    }
}

/// The single character of a field.
fn one(text: &str) -> char {
    let mut chars = text.chars();
    let c = chars.next().unwrap();
    assert_eq!(chars.next(), None, "{text:?} is one character");
    c
}

// D-5.1: each built-in dialect equals its data file.

/// The default units, plane and feed mode and the incremental addresses of
/// `dialect` are those of its data file.
fn assert_default_modes_and_incremental_addresses(dialect: &Dialect, file: &DataFile) {
    let name = dialect.name();
    let units = match dialect.default_units() {
        Units::Millimetre => "mm",
        Units::Inch => "inch",
    };
    assert_eq!(file.default_units, units, "{name}: default units");
    let plane = match dialect.default_plane() {
        Plane::XY => "xy",
        Plane::ZX => "zx",
        Plane::YZ => "yz",
    };
    assert_eq!(file.default_plane, plane, "{name}: default plane");
    let feed_mode = match dialect.default_feed_mode() {
        FeedMode::PerMinute => None,
        FeedMode::PerRevolution => Some("per-revolution"),
        other => panic!("{name}: a feed mode the data files do not have: {other:?}"),
    };
    assert_eq!(
        file.default_feed_mode.as_deref(),
        feed_mode,
        "{name}: default feed mode"
    );
    let incremental: BTreeMap<String, String> = dialect
        .incremental_addresses()
        .map(|(axis, address)| (axis.to_string(), address.to_string()))
        .collect();
    assert_eq!(
        file.incremental_addresses, incremental,
        "{name}: incremental addresses"
    );
}

#[test]
fn every_built_in_dialect_equals_its_data_file() {
    for name in Dialect::BUILT_IN {
        let file = data_file(name);
        let dialect = Dialect::built_in(name).unwrap();
        assert_eq!(file.format, 2, "{name}");
        assert_eq!(file.name, *name);
        assert_eq!(dialect.name(), file.name);

        let comment: Vec<_> = [
            (dialect.semicolon_comments(), ";"),
            (dialect.paren_comments(), "()"),
        ]
        .into_iter()
        .filter_map(|(on, form)| on.then_some(form))
        .collect();
        assert_eq!(file.comment, comment, "{name}: comment");
        let delimiters: Vec<String> = dialect.program_delimiters().map(String::from).collect();
        assert_eq!(file.program_delimiters, delimiters, "{name}: delimiters");
        let skip = dialect.skip_mark().map(String::from).unwrap_or_default();
        assert_eq!(file.block_skip, skip, "{name}: block skip");
        assert_eq!(one(&file.block_number), dialect.block_address(), "{name}");
        let axes: Vec<String> = dialect.axes().map(String::from).collect();
        assert_eq!(file.axes, axes, "{name}: axes");
        let centres = if dialect.absolute_arc_centres() {
            "absolute"
        } else {
            "incremental"
        };
        assert_eq!(file.arc_centres, centres, "{name}: arc centres");
        for (units, arc, radius) in [
            (
                Units::Millimetre,
                &file.arc_tolerance_mm,
                &file.radius_tolerance_mm,
            ),
            (
                Units::Inch,
                &file.arc_tolerance_inch,
                &file.radius_tolerance_inch,
            ),
        ] {
            let arc: Decimal = arc.parse().unwrap();
            let radius: Decimal = radius.parse().unwrap();
            assert_eq!(arc, dialect.arc_tolerance(units), "{name}: arc tolerance");
            assert_eq!(
                radius,
                dialect.radius_tolerance(units),
                "{name}: radius tolerance"
            );
        }
        assert_default_modes_and_incremental_addresses(&dialect, &file);
        for address in ['G', 'M'] {
            assert_eq!(
                dialect.has_complete_table(address),
                file.complete_codes.contains(&address.to_string()),
                "{name}: complete table {address}"
            );
        }
        assert_eq!(
            dialect.max_m_codes(),
            NonZeroU8::new(file.max_m_codes),
            "{name}: M codes per block"
        );
        for (role, text) in file.words.roles() {
            let address = (!text.is_empty()).then(|| one(text));
            assert_eq!(dialect.address(role), address, "{name}: {role:?}");
        }

        let codes: Vec<Row> = dialect
            .codes()
            .map(|(address, code, entry)| {
                let effects = entry.effects().iter().collect();
                (
                    address,
                    code,
                    effects,
                    entry.description().map(String::from),
                )
            })
            .collect();
        assert_eq!(codes, rows(&file), "{name}: codes");
    }
}

#[test]
fn code_keys_are_in_shortest_form() {
    for name in Dialect::BUILT_IN {
        let file = data_file(name);
        for key in file.codes.g.keys().chain(file.codes.m.keys()) {
            let code: Decimal = key.parse().unwrap();
            assert_eq!(*key, code.to_string(), "{name}: code key {key:?}");
            assert!(code.mantissa() >= 0, "{name}: {key}");
        }
    }
}

// D-5.2: sources.

#[test]
fn every_source_is_listed_and_described() {
    let sources = sources();
    // nctab's profiles are not a document about the controls: a code from
    // them has no source rather than the source `nctab`.
    assert!(!sources.contains_key("nctab"));
    for (id, source) in &sources {
        assert!(!source.title.is_empty(), "{id}: title");
        assert!(!source.edition.is_empty(), "{id}: edition or year");
        assert!(!source.access.is_empty(), "{id}: where to obtain it");
    }
    for name in Dialect::BUILT_IN {
        let file = data_file(name);
        for (key, entry) in file.codes.g.iter().chain(&file.codes.m) {
            if let Some(source) = &entry.source {
                assert!(
                    sources.contains_key(source),
                    "{name}: code {key} has the unknown source {source:?}"
                );
            }
        }
        // A limit of M codes has its source, and a source has its limit; so
        // a default feed mode and incremental addresses.
        let given = [
            (
                "max_m_codes",
                file.max_m_codes != 0,
                &file.max_m_codes_source,
            ),
            (
                "default_feed_mode",
                file.default_feed_mode.is_some(),
                &file.default_feed_mode_source,
            ),
            (
                "incremental_addresses",
                !file.incremental_addresses.is_empty(),
                &file.incremental_addresses_source,
            ),
            (
                "words without an address",
                file.words.roles().iter().any(|(_, text)| text.is_empty()),
                &file.words_source,
            ),
        ];
        for (key, value, source) in given {
            match (value, source) {
                (false, None) => {}
                (false, Some(source)) => panic!("{name}: a source {source:?} for no {key}"),
                (true, None) => panic!("{name}: {key} has no source"),
                (true, Some(source)) => assert!(
                    sources.contains_key(source),
                    "{name}: {key} has the unknown source {source:?}"
                ),
            }
        }
    }
}

#[test]
fn the_codes_without_a_source_do_not_grow_in_number() {
    let debt: usize = Dialect::BUILT_IN
        .iter()
        .map(|name| {
            let file = data_file(name);
            file.codes
                .g
                .values()
                .chain(file.codes.m.values())
                .filter(|entry| entry.source.is_none())
                .count()
        })
        .sum();
    assert!(
        debt <= UNSOURCED,
        "{debt} codes have no source, more than the {UNSOURCED} recorded"
    );
    // Kept exact, so that the number recorded never leaves room to grow back.
    assert_eq!(
        debt, UNSOURCED,
        "fewer codes lack a source: lower UNSOURCED to {debt}"
    );
}

// D-5.3: revisions.

#[test]
fn revisions_are_those_of_the_data_files() {
    for name in Dialect::BUILT_IN {
        let file = data_file(name);
        assert!(file.revision >= 1, "{name}");
        assert_eq!(
            Dialect::built_in_revision(name),
            Some(file.revision),
            "{name}"
        );
    }
    assert_eq!(Dialect::built_in_revision("shop"), None);
}

/// The codes of the state specification's table (M-1.1) that 0.3 gave
/// effects, with their effects.
fn m_1_1() -> Vec<(char, u16, &'static str)> {
    let mut codes = vec![
        ('G', 0, "rapid"),
        ('G', 1, "linear"),
        ('G', 2, "arc-cw"),
        ('G', 3, "arc-ccw"),
        ('G', 17, "plane-xy"),
        ('G', 18, "plane-zx"),
        ('G', 19, "plane-yz"),
        ('G', 20, "inch"),
        ('G', 21, "mm"),
        ('G', 28, "reference-return"),
        ('G', 30, "reference-return"),
        ('G', 40, "comp-off"),
        ('G', 41, "comp-left"),
        ('G', 42, "comp-right"),
        ('G', 53, "reference-return"),
        ('G', 80, "cancel-cycle"),
        ('G', 90, "absolute"),
        ('G', 91, "incremental"),
        ('G', 94, "feed-per-minute"),
        ('G', 95, "feed-per-revolution"),
        ('M', 2, "spindle-stop"),
        ('M', 3, "spindle-cw"),
        ('M', 4, "spindle-ccw"),
        ('M', 5, "spindle-stop"),
        ('M', 7, "coolant-on"),
        ('M', 8, "coolant-on"),
        ('M', 9, "coolant-off"),
        ('M', 19, "spindle-stop"),
        ('M', 30, "spindle-stop"),
    ];
    codes.extend([73, 74, 76, 81, 82, 83, 84, 85, 86, 87, 88, 89].map(|code| ('G', code, "cycle")));
    codes
}

/// The tolerances of the revisions of 0.7 and the default modes of revision
/// 3, which every built-in dialect keeps (D-5.1).
fn assert_tolerances_and_default_modes(name: &str, file: &DataFile) {
    assert_eq!(
        [
            file.arc_tolerance_mm.as_str(),
            &file.arc_tolerance_inch,
            &file.radius_tolerance_mm,
            &file.radius_tolerance_inch,
        ],
        ["0.002", "0.0002", "0.003", "0.0003"],
        "{name}"
    );
    assert_eq!(file.default_units, "mm", "{name}");
    let plane = if name == "fanuc-turn" { "zx" } else { "xy" };
    assert_eq!(file.default_plane, plane, "{name}");
}

/// The codes of revision 4 of `name`, with their effects in order: the
/// dictionary of nctab's profile of the same name, the codes of M-1.1 with
/// their effects, and the effects of revision 2 (D-5.1).
fn nctab_dictionary(name: &str) -> BTreeMap<(char, Decimal), Vec<String>> {
    let path = root()
        .join("tests/data/nctab-profiles")
        .join(format!("{name}.toml"));
    let profile: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut expected: BTreeMap<(char, Decimal), Vec<String>> = BTreeMap::new();
    for (table, address) in [("gcodes", 'G'), ("mcodes", 'M')] {
        for key in profile[table].as_table().unwrap().keys() {
            let code = key.strip_prefix(address).unwrap().parse().unwrap();
            expected.insert((address, code), Vec::new());
        }
    }
    for (address, code, effect) in m_1_1() {
        let code = Decimal::new(i64::from(code), 0).unwrap();
        expected.insert((address, code), vec![effect.to_owned()]);
    }
    let code = |address: char, value: i64| (address, Decimal::new(value, 0).unwrap());
    for value in [2, 30] {
        expected
            .get_mut(&code('M', value))
            .unwrap()
            .push("program-end".to_owned());
    }
    if name != "fanuc-turn" {
        expected.insert(code('M', 6), vec!["tool-change".to_owned()]);
    }
    for (value, effect) in [
        (43, "length-comp-positive"),
        (44, "length-comp-negative"),
        (49, "length-comp-off"),
    ] {
        if let Some(effects) = expected.get_mut(&code('G', value)) {
            effects.push(effect.to_owned());
        }
    }
    expected
}

/// The codes of a data file, with their effects in order and their sources.
fn codes_of(file: &DataFile) -> BTreeMap<(char, Decimal), (Vec<String>, Option<String>)> {
    [('G', &file.codes.g), ('M', &file.codes.m)]
        .into_iter()
        .flat_map(|(address, table)| {
            table.iter().map(move |(key, entry)| {
                (
                    (address, key.parse().unwrap()),
                    (entry.effects.clone(), entry.source.clone()),
                )
            })
        })
        .collect()
}

const FANUC: &str = "fanuc-0i-f-handbook";
const FANUC_DESCRIPTIONS: &str = "fanuc-0i-f-descriptions";

/// The codes by which Haas also selects the work offsets `G154 P1` to `P20`.
const HAAS_OFFSETS: [&str; 20] = [
    "110", "111", "112", "113", "114", "115", "116", "117", "118", "119", "120", "121", "122",
    "123", "124", "125", "126", "127", "128", "129",
];

/// The `G` codes that come from their sources from revision 5 on (D-5.1), with
/// their effects and source: those whose axis words are not a move, from
/// FANUC's handbook and descriptions in `fanuc-mill` and from Haas's code
/// pages and manual in `haas-mill`, the codes of the speed group in `fanuc-mill`, and
/// the additional work offsets of both; none in the other dialects.
fn sourced_codes(name: &str) -> BTreeMap<(char, Decimal), (Vec<String>, Option<String>)> {
    let no_move: &[&str] = &["no-move"];
    let mut codes: Vec<(&str, &[&str], &str)> = match name {
        "fanuc-mill" => vec![
            ("4", no_move, FANUC),
            ("10", no_move, FANUC),
            ("51", no_move, FANUC_DESCRIPTIONS),
            ("52", no_move, FANUC),
            ("54.1", &[], FANUC_DESCRIPTIONS),
            ("65", &["call"], FANUC),
            ("66", &["call"], FANUC),
            ("68", no_move, FANUC_DESCRIPTIONS),
            ("92", &["speed-limit", "set-position"], FANUC_DESCRIPTIONS),
            ("96", &["speed-surface"], FANUC),
            ("97", &["speed-rpm"], FANUC),
        ],
        "haas-mill" => vec![
            ("4", no_move, HAAS),
            ("10", no_move, HAAS),
            ("12", &[], HAAS_MANUAL),
            ("13", &[], HAAS_MANUAL),
            ("31", &["reference-return"], HAAS_MANUAL),
            ("47", &["call"], HAAS_MANUAL),
            ("51", no_move, HAAS_MANUAL),
            ("52", no_move, HAAS),
            ("65", &["call"], HAAS),
            ("68", no_move, HAAS_MANUAL),
            ("92", &["set-position"], HAAS),
            ("154", &[], HAAS_MANUAL),
        ],
        _ => vec![],
    };
    if name == "haas-mill" {
        codes.extend(HAAS_OFFSETS.map(|code| (code, &[][..], HAAS_MANUAL)));
    }
    codes
        .iter()
        .map(|&(code, effects, source)| {
            (
                ('G', code.parse().unwrap()),
                (
                    effects.iter().map(|&e| e.to_owned()).collect(),
                    Some(source.to_owned()),
                ),
            )
        })
        .collect()
}

/// The codes of `actual` (of [`codes_of`]), which have no source, with their
/// effects, once the codes of [`sourced_codes`] are checked and taken out
/// of both. nctab's dictionary of `fanuc-mill` has no `G54.1`, `G96` and `G97`,
/// and that of `haas-mill` has no `G110` to `G129`.
fn without_sourced_codes(
    name: &str,
    mut actual: BTreeMap<(char, Decimal), (Vec<String>, Option<String>)>,
    expected: &mut BTreeMap<(char, Decimal), Vec<String>>,
) -> BTreeMap<(char, Decimal), Vec<String>> {
    let new: Vec<(char, Decimal)> = match name {
        "fanuc-mill" => &["54.1", "96", "97"][..],
        "haas-mill" => &HAAS_OFFSETS,
        _ => &[],
    }
    .iter()
    .map(|code| ('G', code.parse().unwrap()))
    .collect();
    for (code, sourced) in sourced_codes(name) {
        assert_eq!(actual.remove(&code), Some(sourced), "{name}: {code:?}");
        let in_nctab = !new.contains(&code);
        assert_eq!(
            expected.remove(&code).is_some(),
            in_nctab,
            "{name}: {code:?}"
        );
    }
    actual
        .into_iter()
        .map(|(code, (effects, source))| {
            assert_eq!(source, None, "{name}: {code:?}");
            (code, effects)
        })
        .collect()
}

/// Revision 1 keeps the behaviour of 0.3 and adds the dictionary of nctab's
/// profile of the same name: its codes and those of M-1.1, the effects of
/// M-1.1, both tables complete, no source throughout. Revision 2 gives
/// effects to the codes 0.3 read by number: `program-end` to `M2` and `M30`,
/// `tool-change` to `M6` but in `fanuc-turn`, and length compensation to
/// `G43`, `G44` and `G49` where the dialect knows them (D-5.1). Revision 5
/// changes the radius tolerance, and gives the codes of [`sourced_codes`]
/// their effects from their sources. `generic-iso`, the `M` codes of
/// `haas-mill` and the `G` codes of `fanuc-turn` follow their sources from
/// revision 5 instead (the next tests). Revision 6 of `fanuc-mill` adds
/// `G51`, `G54.1`, `G66` and `G68` to the codes of [`sourced_codes`].
#[test]
fn the_data_is_the_nctab_dictionary_with_the_effects_of_m_1_1_default_modes_and_tolerances() {
    for name in Dialect::BUILT_IN
        .into_iter()
        .filter(|&name| !matches!(name, "generic-iso" | "haas-mill" | "fanuc-turn"))
    {
        let file = data_file(name);
        let revision = if name == "fanuc-mill" { 6 } else { 5 };
        assert_eq!(file.revision, revision, "{name}");
        assert_tolerances_and_default_modes(name, &file);
        let mut expected = nctab_dictionary(name);
        let actual = without_sourced_codes(name, codes_of(&file), &mut expected);
        assert_eq!(actual, expected, "{name}");
        assert_eq!(file.complete_codes, ["G", "M"], "{name}");
        for (key, entry) in file.codes.g.iter().chain(&file.codes.m) {
            assert_eq!(entry.description, None, "{name}: {key}");
        }
    }
}

/// The `G` codes of revision 5 of `fanuc-turn` (D-5.1), in FANUC's G code
/// system A: from table 3.2 of the handbook, and from the descriptions where
/// they say more than the table.
fn fanuc_turn_revision_5_g_codes() -> BTreeMap<(char, Decimal), (Vec<String>, Option<String>)> {
    let (h, d) = (FANUC, FANUC_DESCRIPTIONS);
    let mut codes: Vec<(i64, &[&str], &str)> = vec![
        (0, &["rapid"], h),
        (1, &["linear"], h),
        (2, &["arc-cw"], h),
        (3, &["arc-ccw"], h),
        (4, &["no-move"], h),
        (10, &["no-move"], h),
        (17, &["plane-xy"], h),
        (18, &["plane-zx"], h),
        (19, &["plane-yz"], h),
        (20, &["inch"], h),
        (21, &["mm"], h),
        (28, &["reference-return"], h),
        (30, &["reference-return"], h),
        (32, &[], h),
        (40, &["comp-off"], h),
        (41, &["comp-left"], h),
        (42, &["comp-right"], h),
        (50, &["speed-limit", "set-position"], d),
        (52, &["no-move"], h),
        (53, &["reference-return"], h),
        (65, &["call"], h),
        (70, &["no-move"], d),
        (80, &["cancel-cycle"], h),
        (90, &["cycle", "no-move"], d),
        (92, &["cycle", "no-move"], d),
        (94, &["cycle", "no-move"], d),
        (96, &["speed-surface"], h),
        (97, &["speed-rpm"], h),
        (98, &["feed-per-minute"], h),
        (99, &["feed-per-revolution"], h),
    ];
    codes.extend((54..=59).map(|code| (code, &[][..], h)));
    codes.extend((71..=76).map(|code| (code, &["call"][..], d)));
    codes.extend([81, 82, 83, 84, 85, 87, 88, 89].map(|code| (code, &["cycle"][..], h)));
    codes
        .into_iter()
        .map(|(code, effects, source)| {
            let effects = effects.iter().map(|&e| e.to_owned()).collect();
            (
                ('G', Decimal::new(code, 0).unwrap()),
                (effects, Some(source.to_owned())),
            )
        })
        .collect()
}

/// Revision 5 of `fanuc-turn` follows FANUC's G code system A (D-5.1): `U`,
/// `W`, `V` are the incremental addresses of `X`, `Z`, `Y` rather than axes,
/// a program starts in feed per revolution, and every `G` code has its
/// source; the `M` codes stay those of revision 4, from nctab's profile.
#[test]
fn fanuc_turn_revision_5_follows_the_g_code_system_a() {
    let file = data_file("fanuc-turn");
    assert_eq!(file.revision, 5);
    assert_tolerances_and_default_modes("fanuc-turn", &file);
    assert_eq!(file.axes, ["X", "Y", "Z", "B", "C"]);
    let incremental: Vec<(&str, &str)> = file
        .incremental_addresses
        .iter()
        .map(|(axis, address)| (axis.as_str(), address.as_str()))
        .collect();
    assert_eq!(
        incremental,
        [("C", "H"), ("X", "U"), ("Y", "V"), ("Z", "W")]
    );
    assert_eq!(
        file.incremental_addresses_source.as_deref(),
        Some(FANUC_DESCRIPTIONS)
    );
    // The `T` word gives the offset number: no offset words (section 8.1).
    let words: Vec<_> = file
        .words
        .roles()
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    assert_eq!(words, ["T", "", "", "F", "S"]);
    assert_eq!(file.words_source.as_deref(), Some(FANUC_DESCRIPTIONS));
    assert_eq!(
        (
            file.default_feed_mode.as_deref(),
            file.default_feed_mode_source.as_deref()
        ),
        (Some("per-revolution"), Some(FANUC_DESCRIPTIONS))
    );
    let actual = codes_of(&file);
    let g: BTreeMap<_, _> = actual
        .iter()
        .filter(|((address, _), _)| *address == 'G')
        .map(|(code, sourced)| (*code, sourced.clone()))
        .collect();
    assert_eq!(g, fanuc_turn_revision_5_g_codes());
    let m: BTreeMap<_, _> = actual
        .into_iter()
        .filter(|((address, _), _)| *address == 'M')
        .map(|(code, (effects, source))| {
            assert_eq!(source, None, "{code:?}");
            (code, effects)
        })
        .collect();
    let nctab: BTreeMap<_, _> = nctab_dictionary("fanuc-turn")
        .into_iter()
        .filter(|((address, _), _)| *address == 'M')
        .collect();
    assert_eq!(m, nctab);
    assert_eq!(file.complete_codes, ["G", "M"]);
    for (key, entry) in file.codes.g.iter().chain(&file.codes.m) {
        assert_eq!(entry.description, None, "{key}");
    }
}

const HAAS: &str = "haas-mill-ngc";
const HAAS_MANUAL: &str = "haas-mill-ngc-manual";

/// The `M` codes of revision 5 of `haas-mill` (D-5.1), all from Haas's mill
/// operator's manual; `docs/research/code-dictionaries.md` gives what each
/// does.
fn haas_mill_revision_5_m_codes() -> BTreeMap<(char, Decimal), Sourced> {
    let none: &[&str] = &[];
    let stop_all: &[&str] = &["tool-change", "spindle-stop", "coolant-off"];
    let mut codes: Vec<(u16, &[&str])> = vec![
        (2, &["program-end"]),
        (3, &["spindle-cw"]),
        (4, &["spindle-ccw"]),
        (5, &["spindle-stop"]),
        (6, stop_all),
        (7, &["coolant-on"]),
        (8, &["coolant-on"]),
        (9, &["coolant-off"]),
        (16, stop_all),
        (19, &["spindle-stop"]),
        (30, &["spindle-stop", "coolant-off", "program-end"]),
        (89, &["spindle-stop"]),
        (199, &["program-end"]),
    ];
    let without_effect = [
        0, 1, 10, 11, 12, 13, 21, 22, 23, 24, 25, 29, 31, 33, 34, 35, 36, 39, 41, 42, 46, 48, 50,
        51, 52, 53, 54, 55, 59, 61, 62, 63, 64, 65, 69, 70, 71, 73, 74, 75, 78, 79, 80, 81, 82, 83,
        84, 86, 88, 90, 91, 95, 96, 97, 98, 99, 104, 105, 109, 116, 117, 130, 131, 138, 139, 158,
        159, 160, 161, 162, 163, 180, 181, 300,
    ];
    codes.extend(without_effect.map(|code| (code, none)));
    codes
        .into_iter()
        .map(|(code, effects)| {
            let effects = effects.iter().map(|&effect| effect.to_owned()).collect();
            (
                ('M', Decimal::new(i64::from(code), 0).unwrap()),
                (effects, Some(HAAS.to_owned())),
            )
        })
        .collect()
}

/// `haas-mill` takes from revision 5 on its `M` codes and its limit of one
/// `M` code per block from Haas's mill operator's manual, the `G` codes of
/// [`sourced_codes`] from Haas's code pages and, from revision 6 on, from
/// chapter 7 of the manual, and keeps the other `G` codes of revision 4
/// (D-5.1).
#[test]
fn haas_mill_takes_its_m_codes_from_the_manual() {
    let file = data_file("haas-mill");
    assert_eq!(file.revision, 6);
    assert_tolerances_and_default_modes("haas-mill", &file);
    assert_eq!(file.complete_codes, ["G", "M"]);
    assert_eq!(
        (file.max_m_codes, file.max_m_codes_source.as_deref()),
        (1, Some(HAAS))
    );
    let mut nctab = nctab_dictionary("haas-mill");
    nctab.retain(|(address, _), _| *address == 'G');
    let mut g = codes_of(&file);
    g.retain(|(address, _), _| *address == 'G');
    assert_eq!(without_sourced_codes("haas-mill", g, &mut nctab), nctab);
    let m: BTreeMap<(char, Decimal), Sourced> = codes_of(&file)
        .into_iter()
        .filter(|((address, _), _)| *address == 'M')
        .map(|(code, (effects, source))| (code, (effects.into_iter().collect(), source)))
        .collect();
    let expected = haas_mill_revision_5_m_codes();
    assert_eq!(expected.len(), 87);
    assert_eq!(m, expected);
    for (key, entry) in file.codes.g.iter().chain(&file.codes.m) {
        assert_eq!(entry.description, None, "{key}");
    }
}

const NIST: &str = "nist-rs274ngc-v3";
const GOST: &str = "gost-20999-83";

/// A code's effects, in any order, and its source.
type Sourced = (BTreeSet<String>, Option<String>);

/// The codes of revision 5 of `generic-iso` (D-5.1): NIST RS274NGC v3 first,
/// GOST 20999-83 for the codes NIST does not have.
/// `docs/research/code-dictionaries.md` gives each code, where the sources
/// differ, and what is left out and why.
fn generic_iso_revision_5() -> BTreeMap<(char, Decimal), Sourced> {
    let none: &[&str] = &[];
    let mut codes: Vec<(char, &str, &[&str], &str)> = vec![
        ('G', "0", &["rapid"], NIST),
        ('G', "1", &["linear"], NIST),
        ('G', "2", &["arc-cw"], NIST),
        ('G', "3", &["arc-ccw"], NIST),
        ('G', "4", none, NIST),
        ('G', "8", none, GOST),
        ('G', "9", none, GOST),
        ('G', "17", &["plane-xy"], NIST),
        ('G', "18", &["plane-zx"], NIST),
        ('G', "19", &["plane-yz"], NIST),
        ('G', "20", &["inch"], NIST),
        ('G', "21", &["mm"], NIST),
        ('G', "28", &["reference-return"], NIST),
        ('G', "30", &["reference-return"], NIST),
        ('G', "40", &["comp-off"], NIST),
        ('G', "41", &["comp-left"], NIST),
        ('G', "42", &["comp-right"], NIST),
        ('G', "43", &["length-comp-positive"], NIST),
        ('G', "49", &["length-comp-off"], NIST),
        ('G', "53", &["reference-return"], NIST),
        ('G', "59.1", none, NIST),
        ('G', "59.2", none, NIST),
        ('G', "59.3", none, NIST),
        ('G', "61", none, NIST),
        ('G', "61.1", none, NIST),
        ('G', "64", none, NIST),
        ('G', "80", &["cancel-cycle"], NIST),
        ('G', "90", &["absolute"], NIST),
        ('G', "91", &["incremental"], NIST),
        ('G', "94", &["feed-per-minute"], NIST),
        ('G', "95", &["feed-per-revolution"], GOST),
        ('G', "96", &["speed-surface"], GOST),
        ('G', "97", &["speed-rpm"], GOST),
        ('G', "98", none, NIST),
        ('G', "99", none, NIST),
        ('M', "0", none, NIST),
        ('M', "1", none, NIST),
        (
            'M',
            "2",
            &["spindle-stop", "coolant-off", "program-end"],
            NIST,
        ),
        ('M', "3", &["spindle-cw"], NIST),
        ('M', "4", &["spindle-ccw"], NIST),
        ('M', "5", &["spindle-stop"], NIST),
        ('M', "6", &["tool-change", "spindle-stop"], NIST),
        ('M', "7", &["coolant-on"], NIST),
        ('M', "8", &["coolant-on"], NIST),
        ('M', "9", &["coolant-off"], NIST),
        ('M', "10", none, GOST),
        ('M', "11", none, GOST),
        ('M', "19", &["spindle-stop"], GOST),
        (
            'M',
            "30",
            &["spindle-stop", "coolant-off", "program-end"],
            NIST,
        ),
        ('M', "48", none, NIST),
        ('M', "49", none, NIST),
        ('M', "58", none, GOST),
        ('M', "59", none, GOST),
        ('M', "60", none, NIST),
    ];
    let keys = ["54", "55", "56", "57", "58", "59"];
    codes.extend(keys.map(|key| ('G', key, none, NIST)));
    let keys = ["81", "82", "83", "84", "85", "86", "87", "88", "89"];
    codes.extend(keys.map(|key| ('G', key, &["cycle"][..], NIST)));
    codes
        .into_iter()
        .map(|(address, key, effects, source)| {
            let effects = effects.iter().map(|&effect| effect.to_owned()).collect();
            (
                (address, key.parse().unwrap()),
                (effects, Some(source.to_owned())),
            )
        })
        .collect()
}

/// Revision 5 of `generic-iso` takes every code from its sources (D-5.1);
/// revision 6 changes the radius tolerance and gives `G96` and `G97` the
/// effects of the speed group.
#[test]
fn generic_iso_revision_6_takes_every_code_from_its_sources() {
    let file = data_file("generic-iso");
    assert_eq!(file.revision, 6);
    assert_tolerances_and_default_modes("generic-iso", &file);
    let expected = generic_iso_revision_5();
    let g = expected
        .keys()
        .filter(|(address, _)| *address == 'G')
        .count();
    assert_eq!((g, expected.len() - g), (50, 19));
    let actual: BTreeMap<(char, Decimal), Sourced> = [('G', &file.codes.g), ('M', &file.codes.m)]
        .into_iter()
        .flat_map(|(address, table)| {
            table.iter().map(move |(key, entry)| {
                let effects = entry.effects.iter().cloned().collect();
                (
                    (address, key.parse().unwrap()),
                    (effects, entry.source.clone()),
                )
            })
        })
        .collect();
    assert_eq!(actual, expected);
    assert_eq!(file.complete_codes, ["G", "M"]);
    for (key, entry) in file.codes.g.iter().chain(&file.codes.m) {
        assert_eq!(entry.description, None, "{key}");
    }
}

// The generated tables.

/// The Rust expression of an effect, as the generated tables write it.
fn effect_expression(effect: Effect) -> String {
    match effect {
        Effect::Motion(Motion::Cycle(code)) => format!("E::Motion(Motion::Cycle({code}))"),
        Effect::Motion(motion) => format!("E::Motion(Motion::{motion:?})"),
        Effect::CancelCycle => "E::CancelCycle".to_owned(),
        Effect::Plane(plane) => format!("E::Plane(Plane::{plane:?})"),
        Effect::Distance(distance) => format!("E::Distance(Distance::{distance:?})"),
        Effect::Compensation(c) => format!("E::Compensation(Compensation::{c:?})"),
        Effect::Units(units) => format!("E::Units(Units::{units:?})"),
        Effect::FeedMode(mode) => format!("E::FeedMode(FeedMode::{mode:?})"),
        Effect::SpeedMode(mode) => format!("E::SpeedMode(SpeedMode::{mode:?})"),
        Effect::SpeedLimit => "E::SpeedLimit".to_owned(),
        Effect::ReferenceReturn => "E::ReferenceReturn".to_owned(),
        Effect::NoMove => "E::NoMove".to_owned(),
        Effect::Call => "E::Call".to_owned(),
        Effect::SetPosition => "E::SetPosition".to_owned(),
        Effect::Spindle(spindle) => format!("E::Spindle(Spindle::{spindle:?})"),
        Effect::Coolant(on) => format!("E::Coolant({on})"),
        Effect::LengthCompensation(mode) => {
            format!("E::LengthCompensation(LengthCompensation::{mode:?})")
        }
        Effect::ToolChange => "E::ToolChange".to_owned(),
        Effect::ProgramEnd => "E::ProgramEnd".to_owned(),
        other => panic!("no expression for {other:?}"),
    }
}

/// The Rust source of the built-in tables, from the data files.
fn generated_tables() -> String {
    let mut out = [
        "//! The code tables of the built-in dialects, generated from",
        "//! `data/dialects/*.toml` by `tests/builtin_data.rs`; do not edit by",
        "//! hand: change the data file, raise its revision and run that test",
        "//! with `NCLEX_BLESS=1`.",
        "",
        "use super::{Builtin, row};",
        "use crate::modal::{",
        "    Compensation, Distance, Effect as E, FeedMode, LengthCompensation, Motion, Plane, SpeedMode,",
        "    Spindle, Units,",
        "};",
        "",
    ]
    .join("\n");
    for name in Dialect::BUILT_IN {
        let file = data_file(name);
        let constant = name.to_uppercase().replace('-', "_");
        let complete: u8 = file
            .complete_codes
            .iter()
            .map(|address| match address.as_str() {
                "G" => 1,
                "M" => 2,
                other => panic!("{name}: complete table {other:?}"),
            })
            .sum();
        writeln!(out).unwrap();
        writeln!(out, "/// `{name}`, revision {}.", file.revision).unwrap();
        writeln!(out, "pub(super) const {constant}: Builtin = Builtin {{").unwrap();
        writeln!(out, "    revision: {},", file.revision).unwrap();
        writeln!(out, "    complete: {complete},").unwrap();
        writeln!(out, "    max_m_codes: {},", file.max_m_codes).unwrap();
        let units = match file.default_units.as_str() {
            "mm" => "Millimetre",
            "inch" => "Inch",
            other => panic!("{name}: default units {other:?}"),
        };
        writeln!(out, "    units: Units::{units},").unwrap();
        writeln!(
            out,
            "    plane: Plane::{},",
            file.default_plane.to_uppercase()
        )
        .unwrap();
        let feed_mode = match file.default_feed_mode.as_deref() {
            None => "PerMinute",
            Some("per-revolution") => "PerRevolution",
            Some(other) => panic!("{name}: default feed mode {other:?}"),
        };
        writeln!(out, "    feed_mode: FeedMode::{feed_mode},").unwrap();
        let incremental: Vec<String> = file
            .axes
            .iter()
            .filter_map(|axis| {
                let address = file.incremental_addresses.get(axis)?;
                Some(format!("(b'{axis}', b'{address}')"))
            })
            .collect();
        assert_eq!(
            incremental.len(),
            file.incremental_addresses.len(),
            "{name}: incremental"
        );
        writeln!(out, "    incremental: &[{}],", incremental.join(", ")).unwrap();
        writeln!(out, "    codes: &[").unwrap();
        for (address, code, effects, description) in rows(&file) {
            let effects: Vec<String> = effects.into_iter().map(effect_expression).collect();
            let description = match description {
                Some(text) => format!("Some({text:?})"),
                None => "None".to_owned(),
            };
            writeln!(
                out,
                "        row(b'{address}', {}, {}, &[{}], {description}),",
                code.mantissa(),
                code.scale(),
                effects.join(", ")
            )
            .unwrap();
        }
        writeln!(out, "    ],").unwrap();
        writeln!(out, "}};").unwrap();
    }
    out
}

#[test]
fn generated_tables_are_current() {
    let path = root().join("src/dialect/builtin.rs");
    let expected = generated_tables();
    if std::env::var_os("NCLEX_BLESS").is_some() {
        std::fs::write(&path, &expected).unwrap();
        return;
    }
    let actual = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        actual == expected,
        "src/dialect/builtin.rs is not generated from the data files; \
         run this test with NCLEX_BLESS=1"
    );
}
