//! The file form of a dialect (feature `serde`).
//!
//! The field names are those of nctab's machine profiles, so a profile file is a
//! dialect file; keys this crate does not use are ignored and left to other
//! tools.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use super::Dialect;

const SEMICOLON: &str = ";";
const PARENTHESES: &str = "()";

/// A dialect as stored in a file.
#[derive(Serialize, Deserialize)]
pub(super) struct DialectFile {
    id: String,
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
        Self::new(file.id)
            .with_paren_comments(paren_comments)
            .with_semicolon_comments(semicolon_comments)
            .with_skip_mark(None)
            .and_then(|d| d.with_program_delimiters(program_delimiters))
            .and_then(|d| d.with_skip_mark(skip_mark))
            .and_then(|d| d.with_block_address(block_address))
            .and_then(|d| d.with_axes(axes))
            .map_err(|error| error.to_string())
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
        Self {
            comment,
            program_delimiters: dialect.program_delimiters().map(String::from).collect(),
            skip_address: dialect.skip_mark().map(String::from).unwrap_or_default(),
            block_number: dialect.block_address().into(),
            axes: dialect.axes().map(String::from).collect(),
            id: dialect.name.into_owned(),
        }
    }
}
