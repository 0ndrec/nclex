//! The dialect guide, `docs/dialects.md`: each of its TOML files loads, or is
//! refused as its first line says; it names every key a dialect is written
//! with, and lists the effects of D-1.4. Its Rust examples run as doctests
//! (`src/lib.rs`).
#![cfg(feature = "serde")]

use std::collections::BTreeSet;

use nclex::dialect::Dialect;

const GUIDE: &str = include_str!("../docs/dialects.md");
const SPEC: &str = include_str!("../docs/spec/dialect.md");

/// The code blocks fenced as `language` in `text`, without their fences.
fn blocks(text: &str, language: &str) -> Vec<String> {
    let fence = format!("```{language}");
    let mut found = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        match &mut current {
            None if line == fence => current = Some(String::new()),
            None => {}
            Some(_) if line == "```" => found.extend(current.take()),
            Some(block) => {
                block.push_str(line);
                block.push('\n');
            }
        }
    }
    assert!(current.is_none(), "an unclosed ```{language} block");
    found
}

#[test]
fn each_toml_file_loads_or_is_refused_as_marked() {
    let files = blocks(GUIDE, "toml");
    assert!(files.len() >= 4, "{} TOML files", files.len());
    for file in files {
        let refused = file
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("# refused: "));
        match refused {
            Some(needle) => {
                let error = toml::from_str::<Dialect>(&file).unwrap_err().to_string();
                assert!(error.contains(needle), "{file}\n{error}");
            }
            None => {
                if let Err(error) = toml::from_str::<Dialect>(&file) {
                    panic!("{file}\n{error}");
                }
            }
        }
    }
}

#[test]
fn the_guide_names_every_key_a_dialect_is_written_with() {
    let written = serde_json::to_value(Dialect::fanuc_mill()).unwrap();
    let words = written["words"].as_object().unwrap().keys();
    for key in written.as_object().unwrap().keys().chain(words) {
        let named = match key.as_str() {
            "format" => "`format = 2`".to_owned(),
            "words" | "codes" => format!("`[{key}"),
            _ => format!("`{key}`"),
        };
        assert!(GUIDE.contains(&named), "the guide does not name {named}");
    }
}

/// The effect names in the table whose header is `| Group | Effects |`.
fn effects(text: &str) -> BTreeSet<String> {
    let table = text
        .split("| Group | Effects |\n|---|---|\n")
        .nth(1)
        .unwrap();
    table
        .lines()
        .take_while(|line| line.starts_with('|'))
        .flat_map(|row| row.split('|').nth(2).unwrap().split('`').skip(1).step_by(2))
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_guide_lists_the_effects_of_d_1_4() {
    let listed = effects(GUIDE);
    assert_eq!(listed.len(), 29);
    assert_eq!(listed, effects(SPEC));
}
