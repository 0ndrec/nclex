//! The file form of a dialect (feature `serde`).
//!
//! The field names are those of nctab's machine profiles, so a profile file is a
//! dialect file; keys this crate does not use are ignored and left to other
//! tools.

use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use super::Dialect;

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
}

fn default_comment() -> Vec<String> {
    Vec::new()
}

fn default_program_delimiters() -> Vec<String> {
    Vec::new()
}

fn default_skip_address() -> String {
    String::new()
}

fn default_block_number() -> String {
    String::new()
}

impl TryFrom<DialectFile> for Dialect {
    type Error = String;

    fn try_from(file: DialectFile) -> Result<Self, String> {
        Ok(Self::new(file.id))
    }
}

impl From<Dialect> for DialectFile {
    fn from(dialect: Dialect) -> Self {
        Self {
            id: dialect.name.into_owned(),
            comment: default_comment(),
            program_delimiters: default_program_delimiters(),
            skip_address: default_skip_address(),
            block_number: default_block_number(),
        }
    }
}
