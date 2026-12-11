//! Dialect files (feature `serde`; dialect specification, sections 3 and 4).
//!
//! A file with `format = 2` is nclex's own form: complete, or based on
//! another dialect, a built-in one by revision or one of the caller's own,
//! which the caller gives ([`DialectFile`], D-3.7). A file without `format`
//! is the form of 0.3, read by the nctab adapter with the differences of
//! D-3.6. A dialect is always written in the complete form of format 2
//! (D-3.5).

use alloc::borrow::{Cow, ToOwned};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize, Serializer};

use super::nctab::{self, Case, FileUnits, ProfileFile, Unused};
use super::{
    AsciiSet, Code, Dialect, DialectError, DialectErrorKind, Tolerance, WordAddresses, WordRole,
    shortest, valid_name,
};
use crate::modal::{
    Compensation, Distance, Effect, FeedMode, LengthCompensation, Motion, Plane, Spindle, Units,
};
use crate::number::Decimal;

/// The format this version reads and writes.
const FORMAT: u8 = 2;

/// The unit systems and the suffixes of their tolerance keys (D-3.4).
const UNIT_KEYS: [(Units, &str); 2] = [(Units::Millimetre, "mm"), (Units::Inch, "inch")];

/// The comment forms of a file.
const SEMICOLON: &str = ";";
const PARENTHESES: &str = "()";

/// The keys of `words`, in the order of [`WordRole::ALL`].
const WORD_KEYS: [&str; 5] = ["tool", "radius_offset", "length_offset", "feed", "speed"];

/// The effects of D-1.4 with their names, in the order of D-1.4; `cycle`
/// stands for the cycle of whatever code has it.
const EFFECTS: [(&str, Effect); 29] = [
    ("rapid", Effect::Motion(Motion::Rapid)),
    ("linear", Effect::Motion(Motion::Linear)),
    ("arc-cw", Effect::Motion(Motion::ArcClockwise)),
    ("arc-ccw", Effect::Motion(Motion::ArcCounterClockwise)),
    ("cycle", Effect::Motion(Motion::Cycle(0))),
    ("cancel-cycle", Effect::CancelCycle),
    ("plane-xy", Effect::Plane(Plane::XY)),
    ("plane-zx", Effect::Plane(Plane::ZX)),
    ("plane-yz", Effect::Plane(Plane::YZ)),
    ("absolute", Effect::Distance(Distance::Absolute)),
    ("incremental", Effect::Distance(Distance::Incremental)),
    ("comp-off", Effect::Compensation(Compensation::Off)),
    ("comp-left", Effect::Compensation(Compensation::Left)),
    ("comp-right", Effect::Compensation(Compensation::Right)),
    (
        "length-comp-off",
        Effect::LengthCompensation(LengthCompensation::Off),
    ),
    (
        "length-comp-positive",
        Effect::LengthCompensation(LengthCompensation::Positive),
    ),
    (
        "length-comp-negative",
        Effect::LengthCompensation(LengthCompensation::Negative),
    ),
    ("inch", Effect::Units(Units::Inch)),
    ("mm", Effect::Units(Units::Millimetre)),
    ("feed-per-minute", Effect::FeedMode(FeedMode::PerMinute)),
    (
        "feed-per-revolution",
        Effect::FeedMode(FeedMode::PerRevolution),
    ),
    ("reference-return", Effect::ReferenceReturn),
    ("spindle-cw", Effect::Spindle(Spindle::Clockwise)),
    ("spindle-ccw", Effect::Spindle(Spindle::CounterClockwise)),
    ("spindle-stop", Effect::Spindle(Spindle::Stopped)),
    ("coolant-on", Effect::Coolant(true)),
    ("coolant-off", Effect::Coolant(false)),
    ("tool-change", Effect::ToolChange),
    ("program-end", Effect::ProgramEnd),
];

/// The name of an effect in files (D-1.4).
fn effect_name(effect: Effect) -> &'static str {
    let effect = match effect {
        Effect::Motion(Motion::Cycle(_)) => Effect::Motion(Motion::Cycle(0)),
        other => other,
    };
    EFFECTS
        .iter()
        .find(|&&(_, e)| e == effect)
        .map_or("", |&(name, _)| name)
}

/// The effect named `name`, for the integer code `code`.
fn effect_named(name: &str, code: u16) -> Option<Effect> {
    EFFECTS
        .iter()
        .find(|&&(n, _)| n == name)
        .map(|&(_, effect)| match effect {
            Effect::Motion(Motion::Cycle(_)) => Effect::Motion(Motion::Cycle(code)),
            other => other,
        })
}

/// A file of either form, with the keys of both, so that a key of the other
/// form is told which form it belongs to (D-4, case 2).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AnyFile {
    format: Option<FormatValue>,
    // Format 2 only.
    name: Option<String>,
    base: Option<String>,
    base_revision: Option<u32>,
    block_skip: Option<String>,
    arc_centres: Option<String>,
    arc_tolerance_mm: Option<FileDecimal>,
    arc_tolerance_inch: Option<FileDecimal>,
    radius_tolerance_mm: Option<FileDecimal>,
    radius_tolerance_inch: Option<FileDecimal>,
    default_units: Option<String>,
    default_plane: Option<String>,
    complete_codes: Option<Vec<String>>,
    words: Option<WordsFile>,
    codes: Option<TablesFile>,
    add: Option<TablesFile>,
    replace: Option<TablesFile>,
    remove: Option<RemoveFile>,
    // Both forms.
    comment: Option<Vec<String>>,
    program_delimiters: Option<Vec<String>>,
    block_number: Option<String>,
    axes: Option<Vec<String>>,
    // The form of 0.3 only: one arc tolerance in program units.
    arc_tolerance: Option<FileDecimal>,
    // nctab's profiles, the form of 0.3.
    id: Option<String>,
    label: Option<String>,
    max_block_number: Option<Unused<Option<i64>>>,
    arc_ijk: Option<Unused<bool>>,
    arc_r: Option<Unused<bool>>,
    arc_center_absolute: Option<bool>,
    diameter_mode: Option<Unused<bool>>,
    tool_word: Option<String>,
    length_comp: Option<String>,
    radius_comp: Option<String>,
    feed: Option<String>,
    spindle: Option<String>,
    incremental: Option<String>,
    absolute: Option<String>,
    planes: Option<BTreeMap<String, String>>,
    toolchange_patterns: Option<Vec<String>>,
    skip_address: Option<String>,
    case: Option<Unused<Case>>,
    decimal_sep: Option<Unused<String>>,
    units: Option<FileUnits>,
    digits: Option<Unused<i64>>,
    gcodes: Option<BTreeMap<String, String>>,
    mcodes: Option<BTreeMap<String, String>>,
}

/// The value of `format`: an integer, or anything else to refuse.
#[derive(Deserialize)]
#[serde(untagged)]
enum FormatValue {
    Integer(i64),
    Other(IgnoredAny),
}

/// A decimal in a file: a string in format 2 (D-3.4); also a number in the
/// form of 0.3, read from its shortest form.
#[derive(Deserialize)]
#[serde(untagged)]
enum FileDecimal {
    Text(String),
    Integer(i64),
    Float(f64),
}

impl FileDecimal {
    /// The text the value stands for.
    fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Integer(value) => value.to_string(),
            Self::Float(value) => value.to_string(),
        }
    }

    /// The value, written either way (the form of 0.3).
    fn value(&self, key: &str) -> Result<Decimal, String> {
        let text = self.text();
        text.parse()
            .map_err(|error| format!("{key}: {text:?} is not a decimal: {error}"))
    }

    /// The value, written as a string (format 2, D-3.4).
    fn string(&self, key: &str) -> Result<Decimal, String> {
        match self {
            Self::Text(_) => self.value(key),
            _ => Err(format!(
                "{key}: write the decimal as a string, \"{}\", so that it is read exactly",
                self.text()
            )),
        }
    }
}

/// `words`: all five addresses, given or not (D-3.2).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WordsFile {
    tool: Option<String>,
    radius_offset: Option<String>,
    length_offset: Option<String>,
    feed: Option<String>,
    speed: Option<String>,
}

/// `codes`, `add` or `replace`: a table of entries for `G` and for `M`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TablesFile {
    #[serde(rename = "G")]
    g: Option<BTreeMap<String, EntryFile>>,
    #[serde(rename = "M")]
    m: Option<BTreeMap<String, EntryFile>>,
}

/// `remove`: the codes of the base this control does not know.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveFile {
    #[serde(rename = "G")]
    g: Option<Vec<String>>,
    #[serde(rename = "M")]
    m: Option<Vec<String>>,
}

/// The entry of a code. Other keys are collected to tell an unquoted key with
/// a point (a table in TOML) from an unknown key.
#[derive(Deserialize)]
struct EntryFile {
    effects: Option<Vec<String>>,
    description: Option<String>,
    #[serde(flatten)]
    #[allow(clippy::zero_sized_map_values, reason = "only the keys are read")]
    rest: BTreeMap<String, IgnoredAny>,
}

/// The values of a dialect's fields, set from a file before they are checked
/// together.
struct Parts {
    paren_comments: bool,
    semicolon_comments: bool,
    program_delimiters: Vec<char>,
    skip_mark: Option<char>,
    block_address: char,
    axes: Vec<char>,
    words: [char; 5],
    absolute_arc_centres: bool,
    arc_tolerance: Tolerance,
    radius_tolerance: Tolerance,
    default_units: Units,
    default_plane: Plane,
    complete: [bool; 2],
    codes: BTreeMap<(char, Decimal), Code>,
}

impl Parts {
    /// The values of `dialect`.
    fn of(dialect: &Dialect) -> Self {
        Self {
            paren_comments: dialect.paren_comments,
            semicolon_comments: dialect.semicolon_comments,
            program_delimiters: dialect.program_delimiters().collect(),
            skip_mark: dialect.skip_mark(),
            block_address: dialect.block_address(),
            axes: dialect.axes().collect(),
            words: WordRole::ALL.map(|role| dialect.address(role)),
            absolute_arc_centres: dialect.absolute_arc_centres,
            arc_tolerance: dialect.arc_tolerance,
            radius_tolerance: dialect.radius_tolerance,
            default_units: dialect.default_units,
            default_plane: dialect.default_plane,
            complete: [
                dialect.has_complete_table('G'),
                dialect.has_complete_table('M'),
            ],
            codes: dialect
                .codes()
                .map(|(address, code, entry)| ((address, code), entry.clone()))
                .collect(),
        }
    }

    /// The dialect of these values under `name`, checked as a whole (D-2): the
    /// roles are set from none, so that no value is compared with a default.
    fn build(self, name: String) -> Result<Dialect, String> {
        let at = |key: &'static str| move |error: DialectError| format!("{key}: {error}");
        let mut dialect = Dialect::generic_iso();
        dialect.name = Cow::Owned(name);
        dialect.skip_mark = None;
        dialect.program_delimiters = AsciiSet::EMPTY;
        dialect.block_address = 0;
        dialect.axes = AsciiSet::EMPTY;
        dialect.addresses = WordAddresses {
            tool: 0,
            radius_offset: 0,
            length_offset: 0,
            feed: 0,
            speed: 0,
        };
        dialect.codes = Cow::Owned(Vec::new());
        dialect.complete = 0;
        dialect = dialect
            .with_paren_comments(self.paren_comments)
            .with_semicolon_comments(self.semicolon_comments)
            .with_absolute_arc_centres(self.absolute_arc_centres)
            .with_program_delimiters(self.program_delimiters)
            .map_err(at("program_delimiters"))?
            .with_skip_mark(self.skip_mark)
            .map_err(at("block_skip"))?
            .with_block_address(self.block_address)
            .map_err(at("block_number"))?;
        for ((key, role), address) in WORD_KEYS.into_iter().zip(WordRole::ALL).zip(self.words) {
            dialect = dialect
                .with_address(role, address)
                .map_err(|error| format!("words.{key}: {error}"))?;
        }
        dialect = dialect.with_axes(self.axes).map_err(at("axes"))?;
        for ((address, code), entry) in self.codes {
            dialect = dialect
                .with_code(address, code, entry)
                .map_err(|error| format!("codes.{address}: {error}"))?;
        }
        let [g, m] = self.complete;
        dialect = dialect
            .with_complete_table('G', g)
            .and_then(|d| d.with_complete_table('M', m))
            .map_err(at("complete_codes"))?;
        for (units, suffix) in UNIT_KEYS {
            dialect = dialect
                .with_arc_tolerance(units, self.arc_tolerance.of(units))
                .map_err(|error| format!("arc_tolerance_{suffix}: {error}"))?
                .with_radius_tolerance(units, self.radius_tolerance.of(units))
                .map_err(|error| format!("radius_tolerance_{suffix}: {error}"))?;
        }
        Ok(dialect
            .with_default_units(self.default_units)
            .with_default_plane(self.default_plane))
    }
}

/// The single character of a key that holds one.
fn one_char(key: &str, text: &str) -> Result<char, String> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(format!("{key} must be one character, not {text:?}")),
    }
}

/// A list of single characters.
fn chars(key: &str, texts: &[String]) -> Result<Vec<char>, String> {
    texts.iter().map(|text| one_char(key, text)).collect()
}

/// Whether `key` is a code in its shortest form (D-3.3): digits without a
/// leading zero before another digit, and a fraction without a trailing zero.
fn is_shortest_key(key: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (whole, fraction) = match key.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (key, None),
    };
    digits(whole)
        && (whole == "0" || !whole.starts_with('0'))
        && fraction.is_none_or(|f| digits(f) && !f.ends_with('0'))
}

/// The code of a key in shortest form; the error shows the key to write
/// where there is one (D-4, case 6).
fn code_key(table: &str, key: &str) -> Result<Decimal, String> {
    if is_shortest_key(key) {
        if let Ok(code) = key.parse() {
            return Ok(code);
        }
    }
    let bare = key.strip_prefix(['G', 'g', 'M', 'm']).unwrap_or(key);
    let numeric = !bare.is_empty() && bare.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let fix = if numeric {
        bare.parse::<Decimal>()
            .ok()
            .map(|code| shortest(code).to_string())
    } else {
        None
    };
    Err(match fix {
        Some(fix) => {
            format!("{table}: \"{key}\" is not a code key in shortest form; write \"{fix}\"")
        }
        None => format!(
            "{table}: \"{key}\" is not a code key: a code is written as its value without the \
             address, such as \"1\" or \"54.1\""
        ),
    })
}

/// The codes of one table, as `(code, entry)`.
fn table(
    path: &str,
    address: char,
    entries: BTreeMap<String, EntryFile>,
) -> Result<Vec<(Decimal, Code)>, String> {
    let mut codes = Vec::new();
    for (key, entry) in entries {
        if let Some(inner) = entry.rest.keys().next() {
            let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            return Err(if digits(&key) && digits(inner) {
                format!(
                    "{path}: write the key \"{key}.{inner}\" in quotes; unquoted, \
                     {key}.{inner} is a table {key} holding {inner}"
                )
            } else {
                format!(
                    "{path}: \"{key}\": unknown key `{inner}`; an entry has `effects` and `description`"
                )
            });
        }
        let code = code_key(path, &key)?;
        codes.push((code, entry_code(path, address, code, entry)?));
    }
    Ok(codes)
}

/// The entry of the code `address``code` (D-4, cases 8 and 9).
fn entry_code(path: &str, address: char, code: Decimal, entry: EntryFile) -> Result<Code, String> {
    let at = format!("{path}: {address}{code}");
    let names = entry.effects.unwrap_or_default();
    let integer = code.to_i64().and_then(|c| u16::try_from(c).ok());
    let mut result = Code::new();
    if !names.is_empty() && integer.is_none() {
        let error = DialectError::new(DialectErrorKind::EffectOnCode(address, code));
        return Err(format!("{at}: {error}"));
    }
    for name in &names {
        let effect = effect_named(name, integer.unwrap_or_default()).ok_or_else(|| {
            let known: Vec<_> = EFFECTS.iter().map(|&(name, _)| name).collect();
            format!(
                "{at}: unknown effect {name:?}; the effects are {}",
                known.join(", ")
            )
        })?;
        result = result
            .with_effect(effect)
            .map_err(|error| match error.kind() {
                DialectErrorKind::ConflictingEffects(a, b) => format!(
                    "{at}: \"{}\" and \"{}\" are effects of one group; a code has at most one of each",
                    effect_name(a),
                    effect_name(b)
                ),
                DialectErrorKind::RepeatedEffect(e) => {
                    format!("{at}: \"{}\" is given twice", effect_name(e))
                }
                _ => format!("{at}: {error}"),
            })?;
    }
    if let Some(description) = entry.description {
        result = result
            .with_description(description)
            .map_err(|error| format!("{at}: {error}"))?;
    }
    Ok(result)
}

/// Checks a name for a file (D-1.2, D-4 case 12).
fn check_name(name: &str) -> Result<(), String> {
    if Dialect::BUILT_IN.contains(&name) {
        return Err(format!(
            "name: \"{name}\" is the name of a built-in dialect: give this dialect a name of \
             its own, or start from the built-in one with base = \"{name}\""
        ));
    }
    if !valid_name(name) {
        let error = DialectError::new(DialectErrorKind::InvalidName);
        return Err(format!("name: {error}"));
    }
    Ok(())
}

/// The base the file names: a built-in dialect at the revision the file
/// names, or the dialect the caller gives (D-3.7; D-4, cases 4, 5, 12, 14).
fn base_dialect(
    base: &str,
    revision: Option<u32>,
    given: Option<&Dialect>,
) -> Result<Dialect, String> {
    if let (Some(dialect), Some(current)) =
        (Dialect::built_in(base), Dialect::built_in_revision(base))
    {
        let Some(revision) = revision else {
            return Err(
                "missing key `base_revision`: the revision of the base's data the file was \
                 written against"
                    .to_owned(),
            );
        };
        if revision != current {
            return Err(format!(
                "base_revision: the file was written against {base} revision {revision}, and \
                 this nclex has revision {current}; the changelog lists what changed: review it \
                 and set base_revision = {current}, or write the dialect in the complete form"
            ));
        }
        return match given {
            Some(given) if given.name() != base => Err(mismatch(base, given)),
            Some(given) if *given != dialect => Err(format!(
                "base: the dialect given as the base has the name {base} but is not the \
                 built-in dialect {base}; give the built-in dialect, or read the file without \
                 a base"
            )),
            _ => Ok(dialect),
        };
    }
    if !valid_name(base) {
        let error = DialectError::new(DialectErrorKind::InvalidName);
        return Err(format!("base: {error}"));
    }
    let Some(given) = given else {
        return Err(format!(
            "base: \"{base}\" is not a built-in dialect; they are {}. A file based on a dialect \
             of your own is read as a DialectFile and given that dialect with \
             DialectFile::based_on",
            Dialect::BUILT_IN.join(", ")
        ));
    };
    if given.name() != base {
        return Err(mismatch(base, given));
    }
    if revision.is_some() {
        return Err(format!(
            "base_revision: \"{base}\" is not a built-in dialect and has no revisions; only a \
             file based on a built-in dialect has `base_revision`"
        ));
    }
    Ok(given.clone())
}

/// The message for a given base that is not the one the file names.
fn mismatch(base: &str, given: &Dialect) -> String {
    format!(
        "base: the file is based on \"{base}\", and the dialect given as its base is \"{}\"",
        given.name()
    )
}

/// Notes that `address``code` is in `table`: a code is in one of `add`,
/// `replace` and `remove`, once (D-4, case 7).
fn note(
    seen: &mut BTreeMap<(char, Decimal), &'static str>,
    address: char,
    code: Decimal,
    table: &'static str,
) -> Result<(), String> {
    match seen.insert((address, code), table) {
        Some(other) if other == table => {
            Err(format!("{table}.{address}: {address}{code} is given twice"))
        }
        Some(other) => Err(format!(
            "{address}{code} is in both {other} and {table}; a code is in one of add, replace and \
             remove"
        )),
        None => Ok(()),
    }
}

impl TryFrom<AnyFile> for Dialect {
    type Error = String;

    fn try_from(file: AnyFile) -> Result<Self, String> {
        file.build(None)
    }
}

impl AnyFile {
    /// The dialect of the file, with the base the caller gives, if any
    /// (D-3.7).
    fn build(self, given: Option<&Dialect>) -> Result<Dialect, String> {
        match self.format {
            None => self.into_0_3(given),
            Some(FormatValue::Integer(2)) => self.into_format_2(given),
            Some(FormatValue::Integer(n)) if n > 2 => Err(format!(
                "format: format {n} is newer than this nclex reads (format {FORMAT}); the file \
                 needs a newer nclex"
            )),
            Some(FormatValue::Integer(n)) => Err(format!(
                "format: there is no format {n}; this nclex reads format {FORMAT}, and the files \
                 of 0.3, which have no `format`"
            )),
            Some(FormatValue::Other(_)) => Err(format!("format: must be the integer {FORMAT}")),
        }
    }
}

impl AnyFile {
    /// The keys of format 2 that the form of 0.3 does not have, and whether
    /// the file gives them.
    fn format_2_keys(&self) -> [(&'static str, bool); 17] {
        [
            ("name", self.name.is_some()),
            ("base", self.base.is_some()),
            ("base_revision", self.base_revision.is_some()),
            ("block_skip", self.block_skip.is_some()),
            ("arc_centres", self.arc_centres.is_some()),
            ("arc_tolerance_mm", self.arc_tolerance_mm.is_some()),
            ("arc_tolerance_inch", self.arc_tolerance_inch.is_some()),
            ("radius_tolerance_mm", self.radius_tolerance_mm.is_some()),
            (
                "radius_tolerance_inch",
                self.radius_tolerance_inch.is_some(),
            ),
            ("default_units", self.default_units.is_some()),
            ("default_plane", self.default_plane.is_some()),
            ("complete_codes", self.complete_codes.is_some()),
            ("words", self.words.is_some()),
            ("codes", self.codes.is_some()),
            ("add", self.add.is_some()),
            ("replace", self.replace.is_some()),
            ("remove", self.remove.is_some()),
        ]
    }

    /// The keys of nctab's profiles that format 2 does not have, and whether
    /// the file gives them.
    fn nctab_keys(&self) -> [(&'static str, bool); 23] {
        [
            ("id", self.id.is_some()),
            ("label", self.label.is_some()),
            ("max_block_number", self.max_block_number.is_some()),
            ("arc_ijk", self.arc_ijk.is_some()),
            ("arc_r", self.arc_r.is_some()),
            ("arc_center_absolute", self.arc_center_absolute.is_some()),
            ("diameter_mode", self.diameter_mode.is_some()),
            ("tool_word", self.tool_word.is_some()),
            ("length_comp", self.length_comp.is_some()),
            ("radius_comp", self.radius_comp.is_some()),
            ("feed", self.feed.is_some()),
            ("spindle", self.spindle.is_some()),
            ("incremental", self.incremental.is_some()),
            ("absolute", self.absolute.is_some()),
            ("planes", self.planes.is_some()),
            ("toolchange_patterns", self.toolchange_patterns.is_some()),
            ("skip_address", self.skip_address.is_some()),
            ("case", self.case.is_some()),
            ("decimal_sep", self.decimal_sep.is_some()),
            ("units", self.units.is_some()),
            ("digits", self.digits.is_some()),
            ("gcodes", self.gcodes.is_some()),
            ("mcodes", self.mcodes.is_some()),
        ]
    }

    /// The form of 0.3: nctab's keys read by the adapter, with the
    /// differences of D-3.6.
    fn into_0_3(self, given: Option<&Dialect>) -> Result<Dialect, String> {
        if let Some((key, _)) = self.format_2_keys().into_iter().find(|&(_, given)| given) {
            return Err(format!(
                "`{key}` is a key of dialect files of format 2: the file lacks `format = 2` at \
                 its top, or is a file of nclex 0.3, which has no `{key}`"
            ));
        }
        if given.is_some() {
            return Err(
                "a file of nclex 0.3 names no base, so it is given none: read it without one"
                    .to_owned(),
            );
        }
        let Some(id) = self.id else {
            return Err("missing key `id`".to_owned());
        };
        let profile = ProfileFile {
            id,
            label: self.label.unwrap_or_default(),
            block_number: self
                .block_number
                .unwrap_or_else(nctab::default_block_number),
            _max_block_number: self.max_block_number.unwrap_or_default(),
            comment: self.comment.unwrap_or_else(nctab::default_comment),
            program_delimiters: self
                .program_delimiters
                .unwrap_or_else(nctab::default_program_delimiters),
            // The axes of 0.3's default, generic-iso's.
            axes: self
                .axes
                .unwrap_or_else(|| Dialect::generic_iso().axes().map(String::from).collect()),
            _arc_ijk: self.arc_ijk.unwrap_or_default(),
            _arc_r: self.arc_r.unwrap_or_default(),
            arc_center_absolute: self.arc_center_absolute.unwrap_or_default(),
            _diameter_mode: self.diameter_mode.unwrap_or_default(),
            tool_word: self.tool_word.unwrap_or_else(nctab::default_tool_word),
            length_comp: self.length_comp.unwrap_or_else(nctab::default_length_comp),
            radius_comp: self.radius_comp.unwrap_or_else(nctab::default_radius_comp),
            feed: self.feed.unwrap_or_else(nctab::default_feed),
            spindle: self.spindle.unwrap_or_else(nctab::default_spindle),
            incremental: self.incremental.unwrap_or_else(nctab::default_incremental),
            absolute: self.absolute.unwrap_or_else(nctab::default_absolute),
            planes: self.planes.unwrap_or_else(nctab::default_planes),
            toolchange_patterns: self
                .toolchange_patterns
                .unwrap_or_else(nctab::default_toolchange_patterns),
            skip_address: self
                .skip_address
                .unwrap_or_else(nctab::default_skip_address),
            _case: self.case.unwrap_or_default(),
            _decimal_sep: self.decimal_sep.unwrap_or_default(),
            units: self.units.unwrap_or_default(),
            _digits: self.digits.unwrap_or_default(),
            gcodes: self.gcodes.unwrap_or_default(),
            mcodes: self.mcodes.unwrap_or_default(),
        };
        let dialect = profile.dialect()?;
        // One value in program units, as 0.3 had: both unit systems'.
        let Some(tolerance) = self.arc_tolerance else {
            return Ok(dialect);
        };
        let tolerance = tolerance.value("arc_tolerance")?;
        dialect
            .with_arc_tolerance(Units::Millimetre, tolerance)
            .and_then(|d| d.with_arc_tolerance(Units::Inch, tolerance))
            .map_err(|error| format!("arc_tolerance: {error}"))
    }

    /// Format 2, complete (D-3.1) or based on another dialect (D-3.2), with
    /// the base the caller gives, if any (D-3.7).
    fn into_format_2(mut self, given: Option<&Dialect>) -> Result<Dialect, String> {
        if let Some((key, _)) = self.nctab_keys().into_iter().find(|&(_, given)| given) {
            return Err(format!(
                "`{key}` is a key of nctab's profiles, not of format 2: a file of that form has \
                 no `format` key, or is read with dialect::nctab"
            ));
        }
        if self.arc_tolerance.is_some() {
            return Err(
                "`arc_tolerance` is the key of nclex 0.3: format 2 gives the arc \
                        tolerance for each unit system, with `arc_tolerance_mm` and \
                        `arc_tolerance_inch`"
                    .to_owned(),
            );
        }
        let Some(name) = self.name.take() else {
            return Err("missing key `name`".to_owned());
        };
        check_name(&name)?;
        let mut parts = if let Some(base) = self.base.take() {
            if self.codes.is_some() {
                return Err(format!(
                    "codes: a file based on another dialect (base = \"{base}\") changes its \
                     codes with add, replace and remove, and has no codes"
                ));
            }
            let mut parts = Parts::of(&base_dialect(&base, self.base_revision, given)?);
            self.set_fields(&mut parts)?;
            self.change_codes(&mut parts, &base)?;
            parts
        } else {
            if given.is_some() {
                return Err(
                    "the file names no base with `base`, so it is given none: read it without one"
                        .to_owned(),
                );
            }
            self.check_complete()?;
            let mut parts = Parts::of(&Dialect::generic_iso());
            self.set_fields(&mut parts)?;
            parts
        };
        if let Some(codes) = self.codes.take() {
            parts.codes.clear();
            for (address, entries) in [('G', codes.g), ('M', codes.m)] {
                let entries = entries.ok_or_else(|| format!("codes: missing table `{address}`"))?;
                for (code, entry) in table(&format!("codes.{address}"), address, entries)? {
                    parts.codes.insert((address, code), entry);
                }
            }
        }
        parts.build(name)
    }

    /// A complete file has every field and none of the based form (D-4,
    /// cases 3 and 4).
    fn check_complete(&self) -> Result<(), String> {
        let based = [
            ("base_revision", self.base_revision.is_some()),
            ("add", self.add.is_some()),
            ("replace", self.replace.is_some()),
            ("remove", self.remove.is_some()),
        ];
        if let Some((key, _)) = based.into_iter().find(|&(_, given)| given) {
            return Err(format!(
                "{key}: only a file based on another dialect, which names it with `base`, has \
                 `{key}`"
            ));
        }
        let fields = [
            ("comment", self.comment.is_some()),
            ("program_delimiters", self.program_delimiters.is_some()),
            ("block_skip", self.block_skip.is_some()),
            ("block_number", self.block_number.is_some()),
            ("axes", self.axes.is_some()),
            ("arc_centres", self.arc_centres.is_some()),
            ("arc_tolerance_mm", self.arc_tolerance_mm.is_some()),
            ("arc_tolerance_inch", self.arc_tolerance_inch.is_some()),
            ("radius_tolerance_mm", self.radius_tolerance_mm.is_some()),
            (
                "radius_tolerance_inch",
                self.radius_tolerance_inch.is_some(),
            ),
            ("default_units", self.default_units.is_some()),
            ("default_plane", self.default_plane.is_some()),
            ("complete_codes", self.complete_codes.is_some()),
            ("words", self.words.is_some()),
            ("codes", self.codes.is_some()),
        ];
        match fields.into_iter().find(|&(_, given)| !given) {
            Some((key, _)) => Err(format!(
                "missing key `{key}`: a complete file of format 2 gives every field, or names a \
                 dialect to start from with `base`"
            )),
            None => Ok(()),
        }
    }

    /// Replaces each tolerance the file gives, one unit system at a time
    /// (D-3.2, D-3.4).
    fn set_tolerances(&mut self, parts: &mut Parts) -> Result<(), String> {
        let tolerances = [
            (
                "arc_tolerance_mm",
                self.arc_tolerance_mm.take(),
                &mut parts.arc_tolerance.mm,
            ),
            (
                "arc_tolerance_inch",
                self.arc_tolerance_inch.take(),
                &mut parts.arc_tolerance.inch,
            ),
            (
                "radius_tolerance_mm",
                self.radius_tolerance_mm.take(),
                &mut parts.radius_tolerance.mm,
            ),
            (
                "radius_tolerance_inch",
                self.radius_tolerance_inch.take(),
                &mut parts.radius_tolerance.inch,
            ),
        ];
        for (key, given, slot) in tolerances {
            if let Some(tolerance) = given {
                *slot = tolerance.string(key)?;
            }
        }
        Ok(())
    }

    /// Replaces each field the file gives, whole (D-3.2).
    fn set_fields(&mut self, parts: &mut Parts) -> Result<(), String> {
        if let Some(forms) = self.comment.take() {
            (parts.semicolon_comments, parts.paren_comments) = (false, false);
            for form in &forms {
                let enabled = match form.as_str() {
                    SEMICOLON => &mut parts.semicolon_comments,
                    PARENTHESES => &mut parts.paren_comments,
                    other => {
                        return Err(format!(
                            "comment: unknown form {other:?}; expected \"{SEMICOLON}\" or \"{PARENTHESES}\""
                        ));
                    }
                };
                if core::mem::replace(enabled, true) {
                    return Err(format!("comment: {form:?} is given twice"));
                }
            }
        }
        if let Some(delimiters) = self.program_delimiters.take() {
            parts.program_delimiters = chars("program_delimiters", &delimiters)?;
        }
        if let Some(skip) = self.block_skip.take() {
            parts.skip_mark = match skip.as_str() {
                "" => None,
                text => Some(one_char("block_skip", text)?),
            };
        }
        if let Some(block) = self.block_number.take() {
            parts.block_address = one_char("block_number", &block)?;
        }
        if let Some(axes) = self.axes.take() {
            parts.axes = chars("axes", &axes)?;
        }
        if let Some(centres) = self.arc_centres.take() {
            parts.absolute_arc_centres = match centres.as_str() {
                "incremental" => false,
                "absolute" => true,
                other => {
                    return Err(format!(
                        "arc_centres: {other:?} is not \"incremental\" or \"absolute\""
                    ));
                }
            };
        }
        self.set_tolerances(parts)?;
        if let Some(units) = self.default_units.take() {
            parts.default_units = units_value(&units)?;
        }
        if let Some(plane) = self.default_plane.take() {
            parts.default_plane = plane_value(&plane)?;
        }
        if let Some(tables) = self.complete_codes.take() {
            parts.complete = [false, false];
            let [g, m] = &mut parts.complete;
            for address in &tables {
                let slot = match address.as_str() {
                    "G" => &mut *g,
                    "M" => &mut *m,
                    other => {
                        return Err(format!("complete_codes: {other:?} is not \"G\" or \"M\""));
                    }
                };
                if core::mem::replace(slot, true) {
                    return Err(format!("complete_codes: {address:?} is given twice"));
                }
            }
        }
        if let Some(words) = self.words.take() {
            let given = [
                words.tool,
                words.radius_offset,
                words.length_offset,
                words.feed,
                words.speed,
            ];
            for ((key, text), slot) in WORD_KEYS.into_iter().zip(given).zip(&mut parts.words) {
                let text = text.ok_or_else(|| {
                    format!("words: missing key `{key}`; words gives all five addresses")
                })?;
                *slot = one_char(&format!("words.{key}"), &text)?;
            }
        }
        Ok(())
    }

    /// Applies `add`, `replace` and `remove` to the codes of the base (D-3.2,
    /// D-4 case 7).
    fn change_codes(&mut self, parts: &mut Parts, base: &str) -> Result<(), String> {
        let mut seen = BTreeMap::new();
        for (name, tables) in [("add", self.add.take()), ("replace", self.replace.take())] {
            let Some(tables) = tables else { continue };
            for (address, entries) in [('G', tables.g), ('M', tables.m)] {
                let path = format!("{name}.{address}");
                for (code, entry) in table(&path, address, entries.unwrap_or_default())? {
                    note(&mut seen, address, code, name)?;
                    let known = parts.codes.contains_key(&(address, code));
                    if name == "add" && known {
                        return Err(format!(
                            "{path}: {address}{code} is known to {base}; to change its entry, use \
                             replace"
                        ));
                    }
                    if name == "replace" && !known {
                        return Err(format!(
                            "{path}: {base} does not know {address}{code}; to add it, use add"
                        ));
                    }
                    parts.codes.insert((address, code), entry);
                }
            }
        }
        if let Some(remove) = self.remove.take() {
            for (address, keys) in [('G', remove.g), ('M', remove.m)] {
                let path = format!("remove.{address}");
                for key in keys.unwrap_or_default() {
                    let code = code_key(&path, &key)?;
                    note(&mut seen, address, code, "remove")?;
                    if parts.codes.remove(&(address, code)).is_none() {
                        return Err(format!("{path}: {base} does not know {address}{code}"));
                    }
                }
            }
        }
        Ok(())
    }
}

/// The value of `default_units` (D-3.1).
fn units_value(text: &str) -> Result<Units, String> {
    match text {
        "mm" => Ok(Units::Millimetre),
        "inch" => Ok(Units::Inch),
        other => Err(format!(
            "default_units: {other:?} is not \"mm\" or \"inch\""
        )),
    }
}

/// The value of `default_plane` (D-3.1).
fn plane_value(text: &str) -> Result<Plane, String> {
    match text {
        "xy" => Ok(Plane::XY),
        "zx" => Ok(Plane::ZX),
        "yz" => Ok(Plane::YZ),
        other => Err(format!(
            "default_plane: {other:?} is not \"xy\", \"zx\" or \"yz\""
        )),
    }
}

/// A dialect as written: the complete form of format 2, keys in the order of
/// D-3.1 (D-3.5).
#[derive(Serialize)]
pub(super) struct WrittenFile {
    format: u8,
    name: String,
    comment: Vec<&'static str>,
    program_delimiters: Vec<String>,
    block_skip: String,
    block_number: String,
    axes: Vec<String>,
    arc_centres: &'static str,
    arc_tolerance_mm: String,
    arc_tolerance_inch: String,
    radius_tolerance_mm: String,
    radius_tolerance_inch: String,
    default_units: &'static str,
    default_plane: &'static str,
    complete_codes: Vec<&'static str>,
    words: WrittenWords,
    codes: WrittenCodes,
}

#[derive(Serialize)]
struct WrittenWords {
    tool: String,
    radius_offset: String,
    length_offset: String,
    feed: String,
    speed: String,
}

#[derive(Serialize)]
struct WrittenCodes {
    #[serde(rename = "G")]
    g: WrittenTable,
    #[serde(rename = "M")]
    m: WrittenTable,
}

/// A code table, in increasing value.
struct WrittenTable(Vec<(String, WrittenEntry)>);

impl Serialize for WrittenTable {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(key, entry)| (key, entry)))
    }
}

#[derive(Serialize)]
struct WrittenEntry {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    effects: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

impl From<Dialect> for WrittenFile {
    fn from(dialect: Dialect) -> Self {
        let comment = [
            (dialect.semicolon_comments, SEMICOLON),
            (dialect.paren_comments, PARENTHESES),
        ]
        .into_iter()
        .filter_map(|(enabled, form)| enabled.then_some(form))
        .collect();
        let address = |role| String::from(dialect.address(role));
        let table = |wanted: char| {
            WrittenTable(
                dialect
                    .codes()
                    .filter(|&(address, _, _)| address == wanted)
                    .map(|(_, code, entry)| {
                        let written = WrittenEntry {
                            effects: entry.effects().iter().map(effect_name).collect(),
                            description: entry.description().map(ToOwned::to_owned),
                        };
                        (code.to_string(), written)
                    })
                    .collect(),
            )
        };
        Self {
            format: FORMAT,
            comment,
            program_delimiters: dialect.program_delimiters().map(String::from).collect(),
            block_skip: dialect.skip_mark().map(String::from).unwrap_or_default(),
            block_number: dialect.block_address().into(),
            axes: dialect.axes().map(String::from).collect(),
            arc_centres: if dialect.absolute_arc_centres {
                "absolute"
            } else {
                "incremental"
            },
            arc_tolerance_mm: dialect.arc_tolerance.mm.to_string(),
            arc_tolerance_inch: dialect.arc_tolerance.inch.to_string(),
            radius_tolerance_mm: dialect.radius_tolerance.mm.to_string(),
            radius_tolerance_inch: dialect.radius_tolerance.inch.to_string(),
            default_units: match dialect.default_units {
                Units::Millimetre => "mm",
                Units::Inch => "inch",
            },
            default_plane: match dialect.default_plane {
                Plane::XY => "xy",
                Plane::ZX => "zx",
                Plane::YZ => "yz",
            },
            complete_codes: ['G', 'M']
                .into_iter()
                .filter(|&address| dialect.has_complete_table(address))
                .map(|address| if address == 'G' { "G" } else { "M" })
                .collect(),
            words: WrittenWords {
                tool: address(WordRole::Tool),
                radius_offset: address(WordRole::RadiusOffset),
                length_offset: address(WordRole::LengthOffset),
                feed: address(WordRole::Feed),
                speed: address(WordRole::Speed),
            },
            codes: WrittenCodes {
                g: table('G'),
                m: table('M'),
            },
            name: dialect.name.into_owned(),
        }
    }
}

/// A dialect file read as a file, before it is a dialect (dialect
/// specification, D-3.7): the first of two steps, which checks the keys and
/// the types of their values. The second, [`into_dialect`](Self::into_dialect)
/// or [`based_on`](Self::based_on), makes every other check and gives the
/// dialect.
///
/// A file based on a dialect of the caller's own names it by name, and is read
/// only in two steps: nclex reads no files, so the caller finds the base by
/// [`base`](Self::base) and gives it. Every other file reads the same in one
/// step, as a [`Dialect`], and in two.
///
/// ```
/// use nclex::dialect::{Dialect, DialectFile};
///
/// // What the shop's controls share, on a built-in dialect.
/// let common: Dialect = toml::from_str(
///     "format = 2\nname = \"shop-common\"\nbase = \"fanuc-mill\"\nbase_revision = 4\n\
///      axes = [\"X\", \"Y\", \"Z\", \"A\"]\n",
/// )?;
/// // One machine, on the shop's own dialect.
/// let file: DialectFile = toml::from_str(
///     "format = 2\nname = \"vmc-3\"\nbase = \"shop-common\"\ndefault_units = \"inch\"\n",
/// )?;
/// assert_eq!(file.base(), Some("shop-common"));
/// let vmc = file.based_on(&common)?;
/// assert_eq!(vmc.name(), "vmc-3");
/// assert_eq!(vmc.axes().collect::<String>(), "XYZA");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Deserialize)]
#[serde(transparent)]
pub struct DialectFile {
    file: AnyFile,
}

impl fmt::Debug for DialectFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DialectFile")
            .field("name", &self.file.name)
            .field("base", &self.base())
            .finish_non_exhaustive()
    }
}

impl DialectFile {
    /// The name of the dialect the file is based on (D-3.2); `None` for a
    /// complete file and for a file that is not of format 2.
    ///
    /// ```
    /// use nclex::dialect::DialectFile;
    ///
    /// let file: DialectFile = toml::from_str("format = 2\nname = \"vmc-3\"\nbase = \"shop-common\"\n")?;
    /// assert_eq!(file.base(), Some("shop-common"));
    /// # Ok::<(), toml::de::Error>(())
    /// ```
    #[must_use]
    pub fn base(&self) -> Option<&str> {
        match self.file.format {
            Some(FormatValue::Integer(2)) => self.file.base.as_deref(),
            _ => None,
        }
    }

    /// The dialect of a file that needs no base from the caller: a complete
    /// file, a file based on a built-in dialect, a file of 0.3; the same
    /// dialect as reading the file in one step (D-3.7).
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectFile};
    ///
    /// let file: DialectFile = toml::from_str(
    ///     "format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 4\n",
    /// )?;
    /// assert_eq!(file.base(), Some("fanuc-mill"));
    /// let shop = file.into_dialect()?;
    /// assert_eq!(shop.axes().collect::<String>(), "XYZABC");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`DialectFileError`] for a file that breaks a rule of D-4, among
    /// them a file based on a dialect that is not built in, which needs
    /// [`based_on`](Self::based_on).
    pub fn into_dialect(self) -> Result<Dialect, DialectFileError> {
        self.file.build(None).map_err(DialectFileError::new)
    }

    /// The dialect of a file based on `base`, the dialect the file names
    /// (D-3.7): one of the caller's own, read from its file or built in code,
    /// or the built-in dialect of that name.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, DialectFile};
    ///
    /// let common = Dialect::new("shop-common")?.with_semicolon_comments(false);
    /// let file: DialectFile = toml::from_str("format = 2\nname = \"vmc-3\"\nbase = \"shop-common\"\n")?;
    /// let vmc = file.based_on(&common)?;
    /// assert!(!vmc.semicolon_comments());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`DialectFileError`] for a file that breaks a rule of D-4, among
    /// them: a file that names no base; a `base` other than `base`'s name; a
    /// built-in name with a dialect that is not that built-in dialect; a
    /// `base_revision` with a base that is not built in.
    pub fn based_on(self, base: &Dialect) -> Result<Dialect, DialectFileError> {
        self.file.build(Some(base)).map_err(DialectFileError::new)
    }
}

/// Why a [`DialectFile`] does not give a dialect (dialect specification,
/// section 4): a message that names the key or code concerned and, where there
/// is one, the fix.
///
/// ```
/// use nclex::dialect::DialectFile;
///
/// let file: DialectFile = toml::from_str("format = 2\nname = \"vmc-3\"\nbase = \"shop-common\"\n")?;
/// let error = file.into_dialect().unwrap_err();
/// assert!(error.to_string().contains("DialectFile::based_on"));
/// # Ok::<(), toml::de::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectFileError {
    message: String,
}

impl DialectFileError {
    const fn new(message: String) -> Self {
        Self { message }
    }
}

impl fmt::Display for DialectFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl core::error::Error for DialectFileError {}
