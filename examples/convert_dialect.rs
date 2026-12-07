//! Converts a dialect file to format 2 (dialect specification, D-8.1).
//!
//! ```text
//! cargo run --example convert_dialect --features serde -- shop.toml
//! ```
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line example reports on the terminal"
)]

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use nclex::dialect::Dialect;

/// Reads the dialect file at `original`, of any form, and writes the dialect
/// in format 2 next to it as `<name>.format2.toml`; returns the path written.
/// The original is never changed and no file is overwritten.
///
/// # Errors
///
/// A message naming the file: it cannot be read or does not load; the
/// dialect's name is one a file cannot take, so the converted file would not
/// load; or the file to write exists or cannot be written.
pub(crate) fn convert(original: &Path) -> Result<PathBuf, String> {
    let shown = original.display();
    let text = fs::read_to_string(original).map_err(|error| format!("{shown}: {error}"))?;
    let dialect: Dialect = toml::from_str(&text).map_err(|error| format!("{shown}: {error}"))?;
    let converted = toml::to_string(&dialect).map_err(|error| format!("{shown}: {error}"))?;
    // A written dialect reads back as the same one (D-3.5), unless a file
    // cannot take its name: then nothing is written.
    match toml::from_str::<Dialect>(&converted) {
        Ok(again) if again == dialect => {}
        Ok(_) => {
            return Err(format!(
                "{shown}: the dialect does not read back as written; please report this"
            ));
        }
        Err(error) => {
            return Err(format!(
                "{shown}: the dialect cannot be a file of format 2 as it is ({}); give it a name \
                 of its own in `id` (or `name`) and convert again",
                error.message()
            ));
        }
    }
    let stem = original
        .file_stem()
        .ok_or_else(|| format!("{shown}: not the path of a file"))?;
    let mut name = stem.to_os_string();
    name.push(".format2.toml");
    let written = original.with_file_name(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&written)
        .map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => {
                format!("{}: exists, and is never overwritten", written.display())
            }
            _ => format!("{}: {error}", written.display()),
        })?;
    file.write_all(converted.as_bytes())
        .map_err(|error| format!("{}: {error}", written.display()))?;
    Ok(written)
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        eprintln!("usage: cargo run --example convert_dialect --features serde -- <dialect file>");
        return ExitCode::FAILURE;
    };
    let original = PathBuf::from(path);
    match convert(&original) {
        Ok(written) => {
            println!("read  {}", original.display());
            println!("wrote {}", written.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
