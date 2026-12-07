//! The file form of a dialect (feature `serde`).
//!
//! The field names are those of nctab's machine profiles, so a profile file is a
//! dialect file; keys this crate does not use are ignored and left to other
//! tools, except `format`, which marks a later file form (M-1.4).

use alloc::borrow::ToOwned;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use super::{Code, Dialect, ToolChange, WordRole};
use crate::modal::{Distance, Effect, Plane};
use crate::number::Decimal;

const SEMICOLON: &str = ";";

/// The error for a file with the key `format` (M-1.4).
const FORMAT_REFUSED: &str = concat!(
    "the key `format` marks a dialect file of a later form (format 2), ",
    "which nclex 0.4 and later read; this version reads files without `format`"
);
const PARENTHESES: &str = "()";
/// nctab's pattern of a tool change by the `T` word.
const T_PATTERN: &str = "T{num}";

/// A dialect as stored in a file.
#[derive(Serialize, Deserialize)]
pub(super) struct DialectFile {
    /// The key of dialect files of format 2 (nclex 0.4): a file that has it
    /// is refused, whatever its value (M-1.4).
    #[serde(default, skip_serializing)]
    format: Option<serde::de::IgnoredAny>,
    /// Required; optional here only so that `format` is reported first.
    #[serde(default)]
    id: Option<String>,
    #[serde(default = "default_comment")]
    comment: Vec<String>,
    #[serde(default = "default_program_delimiters")]
    program_delimiters: Vec<String>,
    #[serde(default = "default_skip_address")]
    skip_address: String,
    #[serde(default = "default_block_number")]
    block_number: String,
    #[serde(default = "default_axes")]
    axes: Vec<String>,
    #[serde(default = "default_tool_word")]
    tool_word: String,
    /// nctab's patterns of a tool change: the tool changes by `M6` if one of
    /// them contains `M06`, else by the `T` word (D-1.1, D-6.2).
    #[serde(default = "default_toolchange_patterns")]
    toolchange_patterns: Vec<String>,
    #[serde(default = "default_length_comp")]
    length_comp: String,
    #[serde(default = "default_radius_comp")]
    radius_comp: String,
    #[serde(default = "default_feed")]
    feed: String,
    #[serde(default = "default_spindle")]
    spindle: String,
    #[serde(default = "default_incremental")]
    incremental: String,
    #[serde(default = "default_absolute")]
    absolute: String,
    #[serde(default)]
    arc_center_absolute: bool,
    /// nclex's own key (M-1.5): a number or a string, written as a string.
    #[serde(default = "default_arc_tolerance")]
    arc_tolerance: FileDecimal,
    #[serde(default = "default_planes")]
    planes: BTreeMap<String, String>,
}

fn default_comment() -> Vec<String> {
    vec![SEMICOLON.to_owned(), PARENTHESES.to_owned()]
}

fn default_program_delimiters() -> Vec<String> {
    vec!["%".to_owned()]
}

fn default_skip_address() -> String {
    "/".to_owned()
}

fn default_block_number() -> String {
    "N".to_owned()
}

fn default_axes() -> Vec<String> {
    Dialect::generic_iso().axes().map(String::from).collect()
}

fn default_tool_word() -> String {
    "T".to_owned()
}

fn default_toolchange_patterns() -> Vec<String> {
    toolchange_patterns(ToolChange::M6)
}

/// The patterns nctab writes for a way of changing tools.
fn toolchange_patterns(tool_change: ToolChange) -> Vec<String> {
    let mut patterns = vec![T_PATTERN.to_owned()];
    if tool_change == ToolChange::M6 {
        patterns.push("M06".to_owned());
    }
    patterns
}

/// Whether a pattern names a tool change by `M6`: it contains `M06` in any
/// case, as nctab judges (D-6.2).
fn is_m6(pattern: &str) -> bool {
    pattern.to_ascii_uppercase().contains("M06")
}

fn default_length_comp() -> String {
    "H".to_owned()
}

fn default_radius_comp() -> String {
    "D".to_owned()
}

fn default_feed() -> String {
    "F".to_owned()
}

fn default_spindle() -> String {
    "S".to_owned()
}

fn default_incremental() -> String {
    "G91".to_owned()
}

fn default_absolute() -> String {
    "G90".to_owned()
}

fn default_arc_tolerance() -> FileDecimal {
    FileDecimal::Text(Dialect::ARC_TOLERANCE.to_string())
}

/// A decimal in a file: a string keeps it exact; a number is read from its
/// shortest form, which is what was written for up to 15 digits.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum FileDecimal {
    Text(String),
    Integer(i64),
    Float(f64),
}

impl FileDecimal {
    fn value(&self, field: &str) -> Result<Decimal, String> {
        let text = match self {
            Self::Text(text) => text.clone(),
            Self::Integer(value) => value.to_string(),
            Self::Float(value) => value.to_string(),
        };
        text.parse()
            .map_err(|error| format!("{field}: {text:?} is not a decimal: {error}"))
    }
}

fn default_planes() -> BTreeMap<String, String> {
    planes(&Dialect::generic_iso())
}

/// The file keys of the word roles.
const ROLES: [(&str, WordRole); 5] = [
    ("tool_word", WordRole::Tool),
    ("length_comp", WordRole::LengthOffset),
    ("radius_comp", WordRole::RadiusOffset),
    ("feed", WordRole::Feed),
    ("spindle", WordRole::Speed),
];

/// The number of a G code written `G17` (either case, leading zeros allowed).
fn g_code(field: &str, text: &str) -> Result<u16, String> {
    let digits = text.strip_prefix(['G', 'g']).unwrap_or_default();
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(code) = digits.parse() {
            return Ok(code);
        }
    }
    Err(format!("{field}: {text:?} is not a G code such as \"G90\""))
}

/// A G code as nctab writes it: at least two digits.
fn g_text(code: u16) -> String {
    format!("G{code:02}")
}

/// The G codes with effects, as `(code, effect)`: the codes the file form
/// can hold.
fn g_effects(dialect: &Dialect) -> impl Iterator<Item = (u16, Effect)> + '_ {
    dialect.codes().flat_map(|(address, code, entry)| {
        let code = code
            .to_i64()
            .and_then(|code| u16::try_from(code).ok())
            .filter(|_| address == 'G');
        entry
            .effects()
            .iter()
            .filter_map(move |effect| code.map(|code| (code, effect)))
    })
}

/// The plane codes of a dialect, as file entries.
fn planes(dialect: &Dialect) -> BTreeMap<String, String> {
    g_effects(dialect)
        .filter_map(|(code, effect)| match effect {
            Effect::Plane(plane) => {
                let [first, second, _] = plane.axes();
                Some((g_text(code), [first, second].iter().collect()))
            }
            _ => None,
        })
        .collect()
}

/// The lowest G code with this effect, or `""`.
fn code_of(dialect: &Dialect, wanted: Effect) -> String {
    g_effects(dialect)
        .find(|&(_, effect)| effect == wanted)
        .map(|(code, _)| g_text(code))
        .unwrap_or_default()
}

/// Takes the effects that match out of every code: a code left with neither
/// effects nor description is no longer known, as in the 0.3 tables, which
/// held only codes with an effect.
fn without_effects(
    mut dialect: Dialect,
    matches: impl Fn(Effect) -> bool,
) -> Result<Dialect, String> {
    let changed: Vec<_> = dialect
        .codes()
        .filter(|(_, _, entry)| entry.effects().iter().any(&matches))
        .map(|(address, code, entry)| (address, code, entry.clone()))
        .collect();
    for (address, code, entry) in changed {
        let mut kept = Code::new();
        if let Some(description) = entry.description() {
            kept = kept
                .with_description(description.to_owned())
                .map_err(|error| error.to_string())?;
        }
        for effect in entry.effects().iter().filter(|&effect| !matches(effect)) {
            kept = kept
                .with_effect(effect)
                .map_err(|error| error.to_string())?;
        }
        dialect = if kept == Code::new() {
            dialect.without_code(address, code)
        } else {
            dialect.with_code(address, code, kept)
        }
        .map_err(|error| error.to_string())?;
    }
    Ok(dialect)
}

/// Makes the G code `code` a code with this one effect.
fn with_g_effect(dialect: Dialect, code: u16, effect: Effect) -> Result<Dialect, String> {
    let entry = Code::new()
        .with_effect(effect)
        .map_err(|error| error.to_string())?;
    dialect
        .with_code('G', Decimal::from_valid_parts(i64::from(code), 0), entry)
        .map_err(|error| error.to_string())
}

/// Replaces every code with the effect by the code written in `text`, if any.
fn distance_code(
    dialect: Dialect,
    field: &str,
    text: &str,
    distance: Distance,
) -> Result<Dialect, String> {
    let effect = Effect::Distance(distance);
    let dialect = without_effects(dialect, |e| e == effect)?;
    if text.is_empty() {
        return Ok(dialect);
    }
    with_g_effect(dialect, g_code(field, text)?, effect)
}

/// The single character of a field that holds one.
fn one_char(field: &str, text: &str) -> Result<char, String> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(format!("{field} must be one character, not {text:?}")),
    }
}

impl TryFrom<DialectFile> for Dialect {
    type Error = String;

    fn try_from(file: DialectFile) -> Result<Self, String> {
        if file.format.is_some() {
            return Err(FORMAT_REFUSED.to_owned());
        }
        let Some(id) = file.id else {
            return Err("missing field `id`".to_owned());
        };
        let mut paren_comments = false;
        let mut semicolon_comments = false;
        for form in &file.comment {
            match form.as_str() {
                SEMICOLON => semicolon_comments = true,
                PARENTHESES => paren_comments = true,
                other => {
                    return Err(format!(
                        "unknown comment form {other:?}; expected \"{SEMICOLON}\" or \"{PARENTHESES}\""
                    ));
                }
            }
        }
        let skip_mark = match file.skip_address.as_str() {
            "" => None,
            text => Some(one_char("skip_address", text)?),
        };
        let program_delimiters = file
            .program_delimiters
            .iter()
            .map(|text| one_char("program_delimiters", text))
            .collect::<Result<Vec<_>, _>>()?;
        let block_address = one_char("block_number", &file.block_number)?;
        let axes = file
            .axes
            .iter()
            .map(|text| one_char("axes", text))
            .collect::<Result<Vec<_>, _>>()?;
        // Delimiters first, with no skip mark yet, so that the conflict check
        // compares with the file's skip mark rather than the default one.
        let mut dialect = Self::unchecked(id)
            .with_paren_comments(paren_comments)
            .with_semicolon_comments(semicolon_comments)
            .with_skip_mark(None)
            .and_then(|d| d.with_program_delimiters(program_delimiters))
            .and_then(|d| d.with_skip_mark(skip_mark))
            .and_then(|d| d.with_block_address(block_address))
            .and_then(|d| d.with_axes(axes))
            .map_err(|error| error.to_string())?;
        let texts = [
            &file.tool_word,
            &file.length_comp,
            &file.radius_comp,
            &file.feed,
            &file.spindle,
        ];
        for ((field, role), text) in ROLES.into_iter().zip(texts) {
            dialect = dialect
                .with_address(role, one_char(field, text)?)
                .map_err(|error| format!("{field}: {error}"))?;
        }
        let tool_change = if file.toolchange_patterns.iter().any(|p| is_m6(p)) {
            ToolChange::M6
        } else {
            ToolChange::TWord
        };
        dialect = dialect
            .with_tool_change(tool_change)
            .map_err(|error| format!("toolchange_patterns: {error}"))?;
        dialect = distance_code(dialect, "absolute", &file.absolute, Distance::Absolute)?;
        dialect = distance_code(
            dialect,
            "incremental",
            &file.incremental,
            Distance::Incremental,
        )?;
        dialect = without_effects(dialect, |e| matches!(e, Effect::Plane(_)))?;
        for (code, axes) in &file.planes {
            let code = g_code("planes", code)?;
            let mut letters = axes.chars().map(|c| c.to_ascii_uppercase());
            let plane = match (letters.next(), letters.next(), letters.next()) {
                (Some(first), Some(second), None) => Plane::from_axes(first, second),
                _ => None,
            }
            .ok_or_else(|| {
                format!("planes: {axes:?} is not a plane; expected \"XY\", \"ZX\" or \"YZ\"")
            })?;
            dialect = with_g_effect(dialect, code, Effect::Plane(plane))?;
        }
        let tolerance = file.arc_tolerance.value("arc_tolerance")?;
        dialect
            .with_absolute_arc_centres(file.arc_center_absolute)
            .with_arc_tolerance(tolerance)
            .map_err(|error| format!("arc_tolerance: {error}"))
    }
}

impl From<Dialect> for DialectFile {
    fn from(dialect: Dialect) -> Self {
        let comment = [
            (dialect.semicolon_comments, SEMICOLON),
            (dialect.paren_comments, PARENTHESES),
        ]
        .into_iter()
        .filter(|&(enabled, _)| enabled)
        .map(|(_, form)| form.to_owned())
        .collect();
        let address = |role| String::from(dialect.address(role));
        Self {
            tool_word: address(WordRole::Tool),
            toolchange_patterns: toolchange_patterns(dialect.tool_change()),
            length_comp: address(WordRole::LengthOffset),
            radius_comp: address(WordRole::RadiusOffset),
            feed: address(WordRole::Feed),
            spindle: address(WordRole::Speed),
            incremental: code_of(&dialect, Effect::Distance(Distance::Incremental)),
            absolute: code_of(&dialect, Effect::Distance(Distance::Absolute)),
            arc_center_absolute: dialect.absolute_arc_centres(),
            arc_tolerance: FileDecimal::Text(dialect.arc_tolerance().to_string()),
            planes: planes(&dialect),
            comment,
            program_delimiters: dialect.program_delimiters().map(String::from).collect(),
            skip_address: dialect.skip_mark().map(String::from).unwrap_or_default(),
            block_number: dialect.block_address().into(),
            axes: dialect.axes().map(String::from).collect(),
            format: None,
            id: Some(dialect.name.into_owned()),
        }
    }
}
