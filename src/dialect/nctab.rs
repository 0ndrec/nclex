//! nctab's machine profiles, read into dialects (feature `serde`; dialect
//! specification, section 6).
//!
//! A [`Profile`] is read from any serde format with nctab's keys and defaults,
//! as nctab 0.2.1 reads them: `id` and `label` are required, and a key nctab
//! does not know is refused. The adapter only reads; a dialect is written in
//! nclex's own form.
//!
//! ```
//! use nclex::dialect::Dialect;
//! use nclex::dialect::nctab::Profile;
//!
//! let text = r#"
//!     id = "shop-mill"
//!     label = "Shop mill"
//!     axes = ["X", "Y", "Z", "A"]
//!
//!     [gcodes]
//!     G00 = "Rapid positioning"
//!     G04 = "Dwell"
//! "#;
//! let profile: Profile = toml::from_str(text)?;
//! assert_eq!(profile.label(), "Shop mill");
//! let shop = Dialect::from(profile);
//! let dwell = shop.code('G', "4".parse()?).unwrap();
//! assert_eq!(dwell.description(), Some("Dwell"));
//! assert!(shop.has_complete_table('G'));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use alloc::borrow::{Cow, ToOwned};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde::Deserialize;

use super::{Code, Dialect, WordRole, valid_name};
use crate::modal::{
    Compensation, Distance, Effect, FeedMode, LengthCompensation, Motion, Plane, Spindle, Units,
};
use crate::number::Decimal;

/// A dialect read from an nctab machine profile, with the profile's label.
///
/// ```
/// use nclex::dialect::nctab::Profile;
///
/// let profile: Profile = toml::from_str("id = \"router\"\nlabel = \"Router\"")?;
/// assert_eq!(profile.dialect().name(), "router");
/// # Ok::<(), toml::de::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "ProfileFile")]
pub struct Profile {
    dialect: Dialect,
    label: String,
}

impl Profile {
    /// The dialect the profile describes.
    ///
    /// ```
    /// use nclex::dialect::nctab::Profile;
    ///
    /// let profile: Profile = toml::from_str("id = \"router\"\nlabel = \"Router\"")?;
    /// assert_eq!(profile.dialect().axes().collect::<String>(), "XYZABC");
    /// # Ok::<(), toml::de::Error>(())
    /// ```
    #[must_use]
    pub const fn dialect(&self) -> &Dialect {
        &self.dialect
    }

    /// The dialect, without the label.
    ///
    /// ```
    /// use nclex::dialect::nctab::Profile;
    ///
    /// let profile: Profile = toml::from_str("id = \"router\"\nlabel = \"Router\"")?;
    /// assert_eq!(profile.into_dialect().name(), "router");
    /// # Ok::<(), toml::de::Error>(())
    /// ```
    #[must_use]
    pub fn into_dialect(self) -> Dialect {
        self.dialect
    }

    /// The profile's label, the name nctab shows for it.
    ///
    /// ```
    /// use nclex::dialect::nctab::Profile;
    ///
    /// let profile: Profile = toml::from_str("id = \"router\"\nlabel = \"Router\"")?;
    /// assert_eq!(profile.label(), "Router");
    /// # Ok::<(), toml::de::Error>(())
    /// ```
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }
}

impl From<Profile> for Dialect {
    /// [`Profile::into_dialect`].
    fn from(profile: Profile) -> Self {
        profile.dialect
    }
}

/// The keys of nctab 0.2.1's profile model, with its defaults; the form of
/// 0.3 fills them itself (D-3.6).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProfileFile {
    pub(super) id: String,
    pub(super) label: String,
    #[serde(default = "default_block_number")]
    pub(super) block_number: String,
    #[serde(default, rename = "max_block_number")]
    pub(super) _max_block_number: Unused<Option<i64>>,
    #[serde(default = "default_comment")]
    pub(super) comment: Vec<String>,
    #[serde(default = "default_program_delimiters")]
    pub(super) program_delimiters: Vec<String>,
    #[serde(default = "default_axes")]
    pub(super) axes: Vec<String>,
    #[serde(default, rename = "arc_ijk")]
    pub(super) _arc_ijk: Unused<bool>,
    #[serde(default, rename = "arc_r")]
    pub(super) _arc_r: Unused<bool>,
    #[serde(default)]
    pub(super) arc_center_absolute: bool,
    #[serde(default, rename = "diameter_mode")]
    pub(super) _diameter_mode: Unused<bool>,
    #[serde(default = "default_tool_word")]
    pub(super) tool_word: String,
    #[serde(default = "default_length_comp")]
    pub(super) length_comp: String,
    #[serde(default = "default_radius_comp")]
    pub(super) radius_comp: String,
    #[serde(default = "default_feed")]
    pub(super) feed: String,
    #[serde(default = "default_spindle")]
    pub(super) spindle: String,
    #[serde(default = "default_incremental")]
    pub(super) incremental: String,
    #[serde(default = "default_absolute")]
    pub(super) absolute: String,
    #[serde(default = "default_planes")]
    pub(super) planes: BTreeMap<String, String>,
    #[serde(default = "default_toolchange_patterns")]
    pub(super) toolchange_patterns: Vec<String>,
    #[serde(default = "default_skip_address")]
    pub(super) skip_address: String,
    #[serde(default, rename = "case")]
    pub(super) _case: Unused<Case>,
    #[serde(default, rename = "decimal_sep")]
    pub(super) _decimal_sep: Unused<String>,
    #[serde(default)]
    pub(super) units: FileUnits,
    #[serde(default, rename = "digits")]
    pub(super) _digits: Unused<i64>,
    #[serde(default)]
    pub(super) gcodes: BTreeMap<String, String>,
    #[serde(default)]
    pub(super) mcodes: BTreeMap<String, String>,
}

/// A key nclex reads, so that a value of the wrong type is refused as nctab
/// refuses it, and does not use (D-6.2).
#[derive(Deserialize, Default)]
pub(super) struct Unused<T>(#[allow(dead_code, reason = "read only to check its type")] T);

/// nctab's `case`: read and not used.
#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub(super) enum Case {
    #[default]
    Upper,
    Lower,
}

/// nctab's `units`: the default units (D-6.2), which nctab does not use.
#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub(super) enum FileUnits {
    #[default]
    Mm,
    Inch,
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|&s| s.to_owned()).collect()
}

pub(super) fn default_block_number() -> String {
    "N".to_owned()
}

pub(super) fn default_comment() -> Vec<String> {
    strings(&[";", "()"])
}

pub(super) fn default_program_delimiters() -> Vec<String> {
    strings(&["%"])
}

fn default_axes() -> Vec<String> {
    strings(&["X", "Y", "Z", "A", "B", "C"])
}

pub(super) fn default_tool_word() -> String {
    "T".to_owned()
}

pub(super) fn default_length_comp() -> String {
    "H".to_owned()
}

pub(super) fn default_radius_comp() -> String {
    "D".to_owned()
}

pub(super) fn default_feed() -> String {
    "F".to_owned()
}

pub(super) fn default_spindle() -> String {
    "S".to_owned()
}

pub(super) fn default_incremental() -> String {
    "G91".to_owned()
}

pub(super) fn default_absolute() -> String {
    "G90".to_owned()
}

pub(super) fn default_planes() -> BTreeMap<String, String> {
    [("G17", "XY"), ("G18", "ZX"), ("G19", "YZ")]
        .into_iter()
        .map(|(code, axes)| (code.to_owned(), axes.to_owned()))
        .collect()
}

pub(super) fn default_toolchange_patterns() -> Vec<String> {
    strings(&["T{num}", "M06"])
}

pub(super) fn default_skip_address() -> String {
    "/".to_owned()
}

/// The codes of the state specification's table (M-1.1) other than the plane
/// and distance codes, which a profile names itself, and the tool change,
/// which its patterns give: nctab's state walk and rules give them their
/// effects whatever the profile's tables say.
const STATE_CODES: &[(char, u16, Effect)] = {
    use Effect as E;
    &[
        ('G', 0, E::Motion(Motion::Rapid)),
        ('G', 1, E::Motion(Motion::Linear)),
        ('G', 2, E::Motion(Motion::ArcClockwise)),
        ('G', 3, E::Motion(Motion::ArcCounterClockwise)),
        ('G', 20, E::Units(Units::Inch)),
        ('G', 21, E::Units(Units::Millimetre)),
        ('G', 28, E::ReferenceReturn),
        ('G', 30, E::ReferenceReturn),
        ('G', 40, E::Compensation(Compensation::Off)),
        ('G', 41, E::Compensation(Compensation::Left)),
        ('G', 42, E::Compensation(Compensation::Right)),
        ('G', 43, E::LengthCompensation(LengthCompensation::Positive)),
        ('G', 44, E::LengthCompensation(LengthCompensation::Negative)),
        ('G', 49, E::LengthCompensation(LengthCompensation::Off)),
        ('G', 53, E::ReferenceReturn),
        ('G', 73, E::Motion(Motion::Cycle(73))),
        ('G', 74, E::Motion(Motion::Cycle(74))),
        ('G', 76, E::Motion(Motion::Cycle(76))),
        ('G', 80, E::CancelCycle),
        ('G', 81, E::Motion(Motion::Cycle(81))),
        ('G', 82, E::Motion(Motion::Cycle(82))),
        ('G', 83, E::Motion(Motion::Cycle(83))),
        ('G', 84, E::Motion(Motion::Cycle(84))),
        ('G', 85, E::Motion(Motion::Cycle(85))),
        ('G', 86, E::Motion(Motion::Cycle(86))),
        ('G', 87, E::Motion(Motion::Cycle(87))),
        ('G', 88, E::Motion(Motion::Cycle(88))),
        ('G', 89, E::Motion(Motion::Cycle(89))),
        ('G', 94, E::FeedMode(FeedMode::PerMinute)),
        ('G', 95, E::FeedMode(FeedMode::PerRevolution)),
        ('M', 2, E::Spindle(Spindle::Stopped)),
        ('M', 2, E::ProgramEnd),
        ('M', 3, E::Spindle(Spindle::Clockwise)),
        ('M', 4, E::Spindle(Spindle::CounterClockwise)),
        ('M', 5, E::Spindle(Spindle::Stopped)),
        ('M', 7, E::Coolant(true)),
        ('M', 8, E::Coolant(true)),
        ('M', 9, E::Coolant(false)),
        ('M', 19, E::Spindle(Spindle::Stopped)),
        ('M', 30, E::Spindle(Spindle::Stopped)),
        ('M', 30, E::ProgramEnd),
    ]
};

/// The single character of a field that holds one.
fn one_char(field: &str, text: &str) -> Result<char, String> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(format!("{field} must be one character, not {text:?}")),
    }
}

/// The code of a key such as `G01` or `G54.1` with the address `address`, in
/// either case: the address, then digits with an optional fraction.
fn code_key(field: &str, address: char, key: &str) -> Result<Decimal, String> {
    let error = || format!("{field}: {key:?} is not a {address} code such as \"{address}01\"");
    let mut chars = key.chars();
    if !chars
        .next()
        .is_some_and(|c| c.eq_ignore_ascii_case(&address))
    {
        return Err(error());
    }
    let digits = chars.as_str();
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(whole) || !all_digits(fraction) {
        return Err(error());
    }
    digits.parse().map_err(|_| error())
}

/// Adds `effect` to the code `address``code`, which becomes known if it was not.
fn with_effect(
    dialect: Dialect,
    address: char,
    code: Decimal,
    effect: Effect,
) -> Result<Dialect, super::DialectError> {
    let entry = dialect.code(address, code).cloned().unwrap_or_default();
    dialect.with_code(address, code, entry.with_effect(effect)?)
}

/// Whether a pattern names a tool change by `M6`: it contains `M06` in any
/// case, as nctab judges (D-6.2).
fn is_m6(pattern: &str) -> bool {
    pattern.to_ascii_uppercase().contains("M06")
}

impl TryFrom<ProfileFile> for Profile {
    type Error = String;

    fn try_from(mut file: ProfileFile) -> Result<Self, String> {
        if !Dialect::BUILT_IN.contains(&file.id.as_str()) && !valid_name(&file.id) {
            return Err(format!(
                "id: {:?} is not a dialect name: 1 to 64 characters from a-z, 0-9 and -, \
                 starting with a letter",
                file.id
            ));
        }
        let label = core::mem::take(&mut file.label);
        Ok(Self {
            dialect: file.dialect()?,
            label,
        })
    }
}

impl ProfileFile {
    /// The dialect of the profile, under its `id` whatever it is.
    pub(super) fn dialect(self) -> Result<Dialect, String> {
        let mut dialect = Dialect::generic_iso();
        dialect.codes = Cow::Borrowed(&[]);
        dialect.complete = 0;
        // nctab's profiles give no limit of M codes (D-6.2).
        dialect.max_m_codes = None;
        let dialect = self.words(dialect)?;
        let mut dialect = self.codes(dialect)?;
        dialect.default_units = match self.units {
            FileUnits::Mm => Units::Millimetre,
            FileUnits::Inch => Units::Inch,
        };
        // nctab starts in the plane its `planes` give `G17` (D-6.2).
        dialect.default_plane = dialect
            .effects('G', 17)
            .into_iter()
            .find_map(|effect| match effect {
                Effect::Plane(plane) => Some(plane),
                _ => None,
            })
            .unwrap_or(Plane::XY);
        dialect.name = Cow::Owned(self.id);
        Ok(dialect)
    }

    /// The lexical fields, the word addresses and the arc centres.
    fn words(&self, mut dialect: Dialect) -> Result<Dialect, String> {
        let mut paren_comments = false;
        let mut semicolon_comments = false;
        for form in &self.comment {
            match form.as_str() {
                ";" => semicolon_comments = true,
                "()" => paren_comments = true,
                other => {
                    return Err(format!(
                        "comment: unknown form {other:?}; expected \";\" or \"()\""
                    ));
                }
            }
        }
        let skip_mark = match self.skip_address.as_str() {
            "" => None,
            text => Some(one_char("skip_address", text)?),
        };
        let program_delimiters = self
            .program_delimiters
            .iter()
            .map(|text| one_char("program_delimiters", text))
            .collect::<Result<Vec<_>, _>>()?;
        let block_address = one_char("block_number", &self.block_number)?;
        let axes = self
            .axes
            .iter()
            .map(|text| one_char("axes", text))
            .collect::<Result<Vec<_>, _>>()?;
        // Delimiters first, with no skip mark yet, so that the conflict check
        // compares with the profile's skip mark rather than the default one.
        dialect = dialect
            .with_paren_comments(paren_comments)
            .with_semicolon_comments(semicolon_comments)
            .with_skip_mark(None)
            .and_then(|d| d.with_program_delimiters(program_delimiters))
            .map_err(|error| format!("program_delimiters: {error}"))?
            .with_skip_mark(skip_mark)
            .map_err(|error| format!("skip_address: {error}"))?
            .with_block_address(block_address)
            .map_err(|error| format!("block_number: {error}"))?
            .with_axes(axes)
            .map_err(|error| format!("axes: {error}"))?;
        let words = [
            ("tool_word", WordRole::Tool, &self.tool_word),
            ("length_comp", WordRole::LengthOffset, &self.length_comp),
            ("radius_comp", WordRole::RadiusOffset, &self.radius_comp),
            ("feed", WordRole::Feed, &self.feed),
            ("spindle", WordRole::Speed, &self.spindle),
        ];
        for (field, role, text) in words {
            dialect = dialect
                .with_address(role, one_char(field, text)?)
                .map_err(|error| format!("{field}: {error}"))?;
        }
        dialect = dialect.with_absolute_arc_centres(self.arc_center_absolute);
        Ok(dialect)
    }

    /// The code tables, the codes of the state keys and the tool change.
    fn codes(&self, mut dialect: Dialect) -> Result<Dialect, String> {
        for (field, address, table) in
            [("gcodes", 'G', &self.gcodes), ("mcodes", 'M', &self.mcodes)]
        {
            let mut keys: BTreeMap<Decimal, &str> = BTreeMap::new();
            for (key, description) in table {
                let code = code_key(field, address, key)?;
                if let Some(other) = keys.insert(code, key) {
                    return Err(format!("{field}: {other:?} and {key:?} are one code"));
                }
                let mut entry = Code::new();
                if !description.is_empty() {
                    entry = entry
                        .with_description(description.clone())
                        .map_err(|error| format!("{field}: {key}: {error}"))?;
                }
                dialect = dialect
                    .with_code(address, code, entry)
                    .map_err(|error| format!("{field}: {key}: {error}"))?;
            }
            dialect = dialect
                .with_complete_table(address, !table.is_empty())
                .map_err(|error| format!("{field}: {error}"))?;
        }
        for &(address, code, effect) in STATE_CODES {
            let code = Decimal::from_valid_parts(i64::from(code), 0);
            dialect = with_effect(dialect, address, code, effect).map_err(|e| e.to_string())?;
        }
        for (key, axes) in &self.planes {
            let code = code_key("planes", 'G', key)?;
            let mut letters = axes.chars().map(|c| c.to_ascii_uppercase());
            let plane = match (letters.next(), letters.next(), letters.next()) {
                (Some(first), Some(second), None) => Plane::from_axes(first, second),
                _ => None,
            }
            .ok_or_else(|| {
                format!("planes: {axes:?} is not a plane; expected \"XY\", \"ZX\" or \"YZ\"")
            })?;
            dialect = with_effect(dialect, 'G', code, Effect::Plane(plane))
                .map_err(|error| format!("planes: {key}: {error}"))?;
        }
        for (field, text, distance) in [
            ("absolute", &self.absolute, Distance::Absolute),
            ("incremental", &self.incremental, Distance::Incremental),
        ] {
            if text.is_empty() {
                continue;
            }
            let code = code_key(field, 'G', text)?;
            dialect = with_effect(dialect, 'G', code, Effect::Distance(distance))
                .map_err(|error| format!("{field}: {error}"))?;
        }
        if self.toolchange_patterns.iter().any(|p| is_m6(p)) {
            let m6 = Decimal::from_valid_parts(6, 0);
            dialect = with_effect(dialect, 'M', m6, Effect::ToolChange)
                .map_err(|error| format!("toolchange_patterns: {error}"))?;
        }
        Ok(dialect)
    }
}
