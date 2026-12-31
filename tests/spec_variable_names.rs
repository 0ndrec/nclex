//! Macro variables with a name: in brackets in every dialect, and without
//! them for the names the dialect gives (lexical specification, L-4.6, L-4.9;
//! dialect specification, D-1.9, D-3.1, D-3.5, D-4).

mod common;

use common::show;
use nclex::dialect::{Dialect, DialectErrorKind};
use nclex::lex::{LineKind, Token, TokenKind, Value, facts, tokens};

/// `fanuc-mill` with the variable names `names`.
fn mill(names: &[&str]) -> Dialect {
    Dialect::fanuc_mill().with_variable_names(names).unwrap()
}

/// The tokens of `line`, other than spaces, and its diagnostic codes.
fn lex(dialect: &Dialect, line: &str) -> (Vec<String>, Vec<&'static str>) {
    let all: Vec<Token<'_>> = tokens(line, dialect).collect();
    let joined: String = all.iter().map(Token::text).collect();
    assert_eq!(joined, line, "tokens must join to the line (L-1.3, G1)");
    (
        all.iter()
            .filter(|token| token.kind() != TokenKind::Space)
            .map(show)
            .collect(),
        all.iter()
            .filter_map(Token::diagnostic)
            .map(|d| d.code().as_str())
            .collect(),
    )
}

#[track_caller]
fn check(dialect: &Dialect, line: &str, expected: &[&str], codes: &[&str]) {
    let expected: Vec<String> = expected.iter().map(|&s| s.to_owned()).collect();
    assert_eq!(lex(dialect, line), (expected, codes.to_vec()), "{line:?}");
}

fn all_built_in() -> impl Iterator<Item = Dialect> {
    Dialect::BUILT_IN
        .into_iter()
        .map(|name| Dialect::built_in(name).unwrap())
}

// --- L-4.6: names in brackets, in every dialect -------------------------------

#[test]
fn l_4_6_a_name_in_brackets_is_assigned_in_every_dialect() {
    for dialect in all_built_in() {
        for line in [
            "[#_ALM]=100",
            "[#_OFSX]=#[#_OFSX]+1.",
            "[#low_rng]=[#1+[#2]]",
            "[#A1]=1",
            "[#_]=1",
            "[#_OFSX[2]]=1.5",
            "[#_OFSX[#1+2]]=1.5",
            "[ #_ALM ] = 100",
            "[#_OFSX[2]\t]=1.",
            "[#_ALM]=",
        ] {
            check(&dialect, line, &[&format!("Macro({line:?})")], &[]);
            assert_eq!(facts(line, &dialect).kind(), LineKind::Other, "{line:?}");
        }
    }
}

#[test]
fn v27_a_comment_ends_the_statement() {
    check(
        &Dialect::fanuc_mill(),
        "[#_ALM]=100(WIDE)",
        &[r#"Macro("[#_ALM]=100")"#, r#"Comment("(WIDE)")"#],
        &[],
    );
    check(
        &Dialect::fanuc_mill(),
        "N10 [#_ALM]=100 ;WIDE",
        &[
            r#"Word(N,10,"N10")"#,
            r#"Macro("[#_ALM]=100")"#,
            r#"Comment(";WIDE")"#,
        ],
        &[],
    );
}

/// Only an assignment to a name is a statement: any other `[` is reported as
/// before, at the bracket.
#[test]
fn l_4_6_any_other_bracket_is_still_reported() {
    for dialect in [Dialect::fanuc_mill(), mill(&["_ALM"])] {
        for line in [
            "[",
            "[]=1",
            "[#]=1",
            "[1]=1",
            "[_ALM]=1",
            "[#_ALM]",
            "[#_ALM] 1",
            "[#_ALM",
            "[#_ALM=1",
            "[#_ALM+1]=1",
            "[#_ALM #1]=1",
            "[# _ALM]=1",
            "[#100]=1",
            "[#1A]=1",
            "[##_ALM]=1",
            "[#[#_ALM]]=1",
            "[[#_ALM]]=1",
            "[#_ALM[1]=1",
            "[#_ALM[1=1",
            "[#_ALM[1][2]]=1",
            "[#_ALM [1]]=1",
            "[#_ALM[[1]]]=1",
            "[#\u{c4}]=1",
        ] {
            let first = tokens(line, &dialect).next().unwrap();
            assert_eq!(
                (
                    first.kind(),
                    first.text(),
                    first.diagnostic().map(|d| d.code().as_str())
                ),
                (TokenKind::Other, "[", Some("unexpected-char")),
                "{line:?}"
            );
        }
    }
}

// --- L-4.6, L-4.9: the names a dialect gives ----------------------------------

#[test]
fn v24_a_given_name_is_a_variable() {
    let dialect = mill(&["_OFSX"]);
    check(
        &dialect,
        "#_OFSX=1. (c)",
        &[r##"Macro("#_OFSX=1.")"##, r#"Comment("(c)")"#],
        &[],
    );
    check(&dialect, "#_OFSX = 1.", &[r##"Macro("#_OFSX = 1.")"##], &[]);
    check(
        &dialect,
        "#_OFSX X1",
        &[r##"Macro("#_OFSX")"##, r#"Word(X,1,"X1")"#],
        &[],
    );
    check(&dialect, "#_ofsx=1", &[r##"Macro("#_ofsx=1")"##], &[]);
    check(
        &dialect,
        "#_OFSX[2]=[#1]",
        &[r##"Macro("#_OFSX[2]=[#1]")"##],
        &[],
    );
}

#[test]
fn v25_a_word_after_a_given_name_is_kept() {
    let dialect = mill(&["_OFSX"]);
    check(
        &dialect,
        "X#_OFSXY5.",
        &[r##"Word(X,"#_OFSX","X#_OFSX")"##, r#"Word(Y,5,"Y5.")"#],
        &[],
    );
    check(
        &dialect,
        "G0X-#_OFSX[2]Y5.",
        &[
            r#"Word(G,0,"G0")"#,
            r#"Word(X,"-#_OFSX[2]","X-#_OFSX[2]")"#,
            r#"Word(Y,5,"Y5.")"#,
        ],
        &[],
    );
}

#[test]
fn v26_a_name_that_is_not_given_is_reported() {
    let codes = ["bad-macro", "unexpected-char", "word-no-value"];
    let expected = [r##"Other("#")"##, r#"Other("_")"#, r#"Other("OFSZ")"#];
    let given = mill(&["_OFSX"]);
    check(&given, "#_OFSZ", &expected, &codes);
    for dialect in all_built_in() {
        check(&dialect, "#_OFSZ", &expected, &codes);
    }
    // A part of a given name is not the name.
    let short = tokens("#_OFS=1", &given).next().unwrap();
    assert_eq!(short.kind(), TokenKind::Other);
    // Nor is a name without `#`, or with a space after it.
    for line in ["_OFSX=1", "# _OFSX=1"] {
        let first = tokens(line, &given).next().unwrap();
        assert_eq!(first.kind(), TokenKind::Other, "{line:?}");
    }
}

#[test]
fn l_4_6_the_longest_name_is_taken_in_any_order() {
    for names in [["_A", "_ABC", "_AB"], ["_ABC", "_AB", "_A"]] {
        let dialect = mill(&names);
        for (line, value, rest) in [
            ("X#_AY1", "#_A", "Y1"),
            ("X#_ABY1", "#_AB", "Y1"),
            ("X#_ABCY1", "#_ABC", "Y1"),
            ("X#_abcY1", "#_abc", "Y1"),
        ] {
            let mut all = tokens(line, &dialect);
            assert_eq!(
                all.next().unwrap().kind(),
                TokenKind::Word {
                    address: 'X',
                    value: Value::Expression(value)
                },
                "{line:?}"
            );
            assert_eq!(all.next().unwrap().text(), rest, "{line:?}");
        }
    }
}

/// What follows the name is never dropped in silence: a digit or `_` that
/// would make another name is reported.
#[test]
fn l_4_6_a_longer_name_that_is_not_given_is_reported() {
    let dialect = mill(&["_OFS"]);
    check(
        &dialect,
        "X#_OFS2",
        &[r##"Word(X,"#_OFS","X#_OFS")"##, r#"Other("2")"#],
        &["unexpected-char"],
    );
    check(
        &dialect,
        "#_OFSX=1.",
        &[
            r##"Macro("#_OFS")"##,
            r#"Other("X")"#,
            r#"Other("=")"#,
            r#"Other("1")"#,
            r#"Other(".")"#,
        ],
        &[
            "word-no-value",
            "unexpected-char",
            "unexpected-char",
            "unexpected-char",
        ],
    );
}

#[test]
fn l_4_7_a_keyword_may_be_followed_by_a_name() {
    check(
        &mill(&["_OFSX"]),
        "GOTO#_OFSX",
        &[r#"Macro("GOTO#_OFSX")"#],
        &[],
    );
}

/// A long line of openings is read in one pass: were each to look for its
/// closing bracket, this would take minutes.
#[test]
fn l_4_6_a_line_of_openings_is_read_in_one_pass() {
    let line = "[#_[".repeat(1 << 18);
    assert_eq!(tokens(&line, &Dialect::fanuc_mill()).count(), line.len());
}

/// Numbers and bracketed groups are read as in the dialect without names.
#[test]
fn l_4_6_names_change_nothing_else() {
    let (plain, named) = (Dialect::fanuc_mill(), mill(&["_OFSX", "A"]));
    for line in [
        "#100=#101+1 (c)",
        "#[#1]=5",
        "X#100Y5.",
        "X[#1+2]",
        "#",
        "X#",
        "A1.",
        "_OFSX",
        "[#1]=1",
    ] {
        assert_eq!(lex(&plain, line), lex(&named, line), "{line:?}");
    }
}

// --- D-1.9: the names of a dialect ----------------------------------------------

#[test]
fn d_1_9_no_built_in_dialect_has_names() {
    for dialect in all_built_in() {
        assert_eq!(dialect.variable_names().count(), 0, "{}", dialect.name());
    }
    assert_eq!(Dialect::new("shop").unwrap().variable_names().count(), 0);
}

#[test]
fn d_1_9_names_are_kept_in_upper_case_and_in_order() {
    let dialect = mill(&["low_rng", "_OFSZ", "_ofsx", "A1"]);
    let names: Vec<&str> = dialect.variable_names().collect();
    assert_eq!(names, ["A1", "LOW_RNG", "_OFSX", "_OFSZ"]);
    assert_eq!(dialect, mill(&["A1", "_OFSX", "LOW_RNG", "_OFSZ"]));
    assert_ne!(dialect, Dialect::fanuc_mill());
    // The names are replaced, not added to.
    let other = dialect.with_variable_names(["_ALM"]).unwrap();
    assert_eq!(other.variable_names().collect::<Vec<_>>(), ["_ALM"]);
    assert_eq!(
        other.with_variable_names([""; 0]).unwrap(),
        Dialect::fanuc_mill()
    );
}

#[test]
fn d_1_9_a_name_is_letters_digits_and_underscores() {
    let long = "A".repeat(64);
    assert_eq!(mill(&[&long]).variable_names().next(), Some(&*long));
    let too_long = "A".repeat(65);
    for bad in [
        "", "1", "1A", "#_OFSX", "_OFS X", " _OFSX", "_OFS-X", "_OFSX[1]", "\u{c4}", &too_long,
    ] {
        let error = Dialect::fanuc_mill()
            .with_variable_names(["_ALM", bad])
            .unwrap_err();
        assert_eq!(
            error.kind(),
            DialectErrorKind::InvalidVariableName,
            "{bad:?}"
        );
        assert_eq!(
            error.to_string(),
            "a variable name is 1 to 64 ASCII letters, digits and '_', without '#', and does \
             not start with a digit"
        );
    }
    let error = Dialect::fanuc_mill()
        .with_variable_names(["_OFSX", "_ALM", "_ofsx"])
        .unwrap_err();
    assert_eq!(error.kind(), DialectErrorKind::RepeatedVariableName);
    assert_eq!(
        error.to_string(),
        "a variable name is given twice; names are the same in either case"
    );
}

// --- The state and lint ---------------------------------------------------------

/// The same under the dialects of Haas and FANUC controls, mill and lathe:
/// given names leave the other words of the line, the position they give is
/// unknown, and lint has nothing to say.
#[cfg(feature = "lint")]
#[test]
fn named_variables_under_the_haas_and_fanuc_dialects() {
    use nclex::lint::lint;
    use nclex::program::Program;
    use nclex::state::states;

    for (base, other) in [("haas-mill", 'Y'), ("fanuc-mill", 'Y'), ("fanuc-turn", 'Z')] {
        let text = format!(
            "%\nO1234\nG54\nG0 X0 {other}0\n[#_ALM]=0\n[#_OFSX[2]]=1.5 (C)\n#_OFSX=1.\n\
             G0 X#_OFSX{other}5.\nX-#_OFSX[2]{other}6.\nX[#_OFSX]{other}7.\nM#LOW_RNG\n\
             IF[#_OFSX GT 0]GOTO10\nM30\n%\n"
        );
        let plain = Dialect::built_in(base).unwrap();
        let named = plain
            .clone()
            .with_variable_names(["_OFSX", "LOW_RNG"])
            .unwrap();
        let program = Program::new(text.as_str(), named).unwrap();
        let found = lint(&program);
        assert!(found.diagnostics().is_empty(), "{base}: {found:?}");
        let states: Vec<_> = states(&program).map(|(_, state)| state).collect();
        let at = |line: usize, axis| states[line].position(axis).map(|v| v.to_string());
        for (line, x, y) in [
            (6, Some("0"), "0"),
            (7, None, "5"),
            (8, None, "6"),
            (9, None, "7"),
        ] {
            assert_eq!(at(line, 'X').as_deref(), x, "{base}, line {line}");
            assert_eq!(at(line, other).as_deref(), Some(y), "{base}, line {line}");
        }
        // Without the names, only the lines that need them are reported.
        let program = Program::new(text.as_str(), plain).unwrap();
        let mut lines: Vec<_> = lint(&program)
            .diagnostics()
            .iter()
            .filter_map(nclex::lint::Diagnostic::line)
            .collect();
        lines.dedup();
        assert_eq!(lines, [6, 7, 8, 10], "{base}");
    }
}

// --- D-3, D-4: files ---------------------------------------------------------------

#[cfg(feature = "serde")]
mod files {
    use super::mill;
    use nclex::dialect::Dialect;

    fn load(text: &str) -> Result<Dialect, toml::de::Error> {
        toml::from_str(text)
    }

    /// A file named `shop` based on `fanuc-mill`, with `extra`.
    fn based(extra: &str) -> String {
        format!("format = 2\nname = \"shop\"\nbase = \"fanuc-mill\"\nbase_revision = 6\n{extra}")
    }

    #[test]
    fn d_3_1_names_are_read_and_written_when_given() {
        let dialect = load(&based("variable_names = [\"_OFSZ\", \"_ofsx\"]\n")).unwrap();
        assert!(dialect.variable_names().eq(["_OFSX", "_OFSZ"]));
        assert!(
            dialect
                .variable_names()
                .eq(mill(&["_OFSX", "_OFSZ"]).variable_names())
        );
        let text = toml::to_string(&dialect).unwrap();
        assert!(
            text.contains("\nvariable_names = [\"_OFSX\", \"_OFSZ\"]\n"),
            "{text}"
        );
        assert_eq!(load(&text).unwrap(), dialect);
        // Without names, the file is what it was before the key.
        let without = dialect.clone().with_variable_names([""; 0]).unwrap();
        let text = toml::to_string(&without).unwrap();
        assert!(!text.contains("variable_names"), "{text}");
        assert_eq!(load(&text).unwrap(), without);
        assert_eq!(load(&based("")).unwrap(), without);
        assert_eq!(load(&based("variable_names = []\n")).unwrap(), without);
    }

    #[test]
    fn d_3_2_a_file_based_on_a_haas_or_fanuc_dialect_gives_names() {
        for base in ["haas-mill", "fanuc-mill", "fanuc-turn"] {
            let revision = Dialect::built_in_revision(base).unwrap();
            let text = format!(
                "format = 2\nname = \"shop\"\nbase = \"{base}\"\nbase_revision = {revision}\n\
                 variable_names = [\"_OFSX\"]\n"
            );
            let dialect = load(&text).unwrap();
            assert!(dialect.variable_names().eq(["_OFSX"]), "{base}");
            // Only the names differ from the base.
            let base = Dialect::built_in(base).unwrap();
            assert!(dialect.codes().eq(base.codes()));
            assert!(dialect.axes().eq(base.axes()));
        }
    }

    #[test]
    fn d_4_a_text_that_is_not_a_name_is_refused_by_its_text() {
        for (value, message) in [
            (
                r##"["_ALM", "#_OFSX"]"##,
                "variable_names: \"#_OFSX\": a variable name is 1 to 64",
            ),
            (
                r#"["100"]"#,
                "variable_names: \"100\": a variable name is 1 to 64",
            ),
            (
                r#"[""]"#,
                "variable_names: \"\": a variable name is 1 to 64",
            ),
            (
                r#"["_OFSX", "_ofsx"]"#,
                "variable_names: \"_ofsx\": a variable name is given twice",
            ),
        ] {
            let error = load(&based(&format!("variable_names = {value}\n")))
                .unwrap_err()
                .to_string();
            assert!(error.contains(message), "{value}: {error}");
        }
        for value in ["\"_OFSX\"", "[1]", "true"] {
            assert!(
                load(&based(&format!("variable_names = {value}\n"))).is_err(),
                "{value}"
            );
        }
    }
}
