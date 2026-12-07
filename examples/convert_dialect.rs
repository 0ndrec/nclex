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

use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Converts the dialect file at `original`; returns the path written.
///
/// # Errors
///
/// Not implemented yet.
pub(crate) fn convert(original: &Path) -> Result<PathBuf, String> {
    Err(format!("{}: not converted yet", original.display()))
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
