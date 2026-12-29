//! Tokens of a line (lexical specification, sections 2, 4, 5 and 7).
//!
//! Tokens are written as in section 8 of the specification:
//! `Word(address,value,"text")` and `Kind("text")`, with numeric values as
//! `Decimal` prints them (L-5.3).

mod common;

use common::show;
use nclex::dialect::Dialect;
use nclex::lex::{DiagnosticCode, Severity, Token, tokens};

/// The tokens and diagnostic codes of `line` in `dialect`.
fn lex_in(dialect: &Dialect, line: &str) -> (Vec<String>, Vec<&'static str>) {
    let all: Vec<Token<'_>> = tokens(line, dialect).collect();
    let joined: String = all.iter().map(Token::text).collect();
    assert_eq!(joined, line, "tokens must join to the line (L-1.3, G1)");
    let codes = all
        .iter()
        .filter_map(Token::diagnostic)
        .map(|d| d.code().as_str())
        .collect();
    (all.iter().map(show).collect(), codes)
}

fn lex(line: &str) -> (Vec<String>, Vec<&'static str>) {
    lex_in(&Dialect::fanuc_mill(), line)
}

#[track_caller]
fn check(line: &str, expected: &[&str], codes: &[&str]) {
    assert_eq!(
        lex(line),
        (to_strings(expected), codes.to_vec()),
        "{line:?}"
    );
}

fn to_strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

// --- Section 8: test vectors -------------------------------------------------

#[test]
fn v01_words_with_every_number_form() {
    check(
        "N10 G01 X-1.5 Y.5 Z 2. F300",
        &[
            r#"Word(N,10,"N10")"#,
            r#"Space(" ")"#,
            r#"Word(G,1,"G01")"#,
            r#"Space(" ")"#,
            r#"Word(X,-1.5,"X-1.5")"#,
            r#"Space(" ")"#,
            r#"Word(Y,0.5,"Y.5")"#,
            r#"Space(" ")"#,
            r#"Word(Z,2,"Z 2.")"#,
            r#"Space(" ")"#,
            r#"Word(F,300,"F300")"#,
        ],
        &[],
    );
}

#[test]
fn v02_signs_and_leading_zeros() {
    check(
        "X+.5 Y010.500",
        &[
            r#"Word(X,0.5,"X+.5")"#,
            r#"Space(" ")"#,
            r#"Word(Y,10.500,"Y010.500")"#,
        ],
        &[],
    );
}

#[test]
fn v03_words_without_spaces() {
    check("G1X1", &[r#"Word(G,1,"G1")"#, r#"Word(X,1,"X1")"#], &[]);
}

#[test]
fn v04_unclosed_comment() {
    check(
        "(unclosed",
        &[r#"Comment("(unclosed")"#],
        &["unclosed-comment"],
    );
}

#[test]
fn v05_semicolon_comment_contains_parentheses() {
    check(
        "X1 ; note (x)",
        &[
            r#"Word(X,1,"X1")"#,
            r#"Space(" ")"#,
            r#"Comment("; note (x)")"#,
        ],
        &[],
    );
}

#[test]
fn v06_block_skip() {
    check(
        "/N10 X1",
        &[
            r#"Skip("/")"#,
            r#"Word(N,10,"N10")"#,
            r#"Space(" ")"#,
            r#"Word(X,1,"X1")"#,
        ],
        &[],
    );
}

#[test]
fn v07_block_skip_with_level() {
    check(
        "/3 X1",
        &[r#"Skip("/3")"#, r#"Space(" ")"#, r#"Word(X,1,"X1")"#],
        &[],
    );
}

#[test]
fn v08_skip_mark_after_content() {
    check(
        "X1 /2",
        &[
            r#"Word(X,1,"X1")"#,
            r#"Space(" ")"#,
            r#"Other("/")"#,
            r#"Other("2")"#,
        ],
        &["unexpected-char", "unexpected-char"],
    );
}

#[test]
fn v09_program_delimiter() {
    check("%", &[r#"Delimiter("%")"#], &[]);
}

#[test]
fn v10_macro_assignment() {
    check(
        "#100=#101+1 (c)",
        &[
            r##"Macro("#100=#101+1")"##,
            r#"Space(" ")"#,
            r#"Comment("(c)")"#,
        ],
        &[],
    );
}

#[test]
fn v11_hash_without_variable() {
    check("#", &[r##"Other("#")"##], &["bad-macro"]);
}

#[test]
fn v12_macro_keyword_if() {
    check("IF[#1GT0]GOTO10", &[r#"Macro("IF[#1GT0]GOTO10")"#], &[]);
}

#[test]
fn v13_go_to_with_space() {
    check("GO TO 10", &[r#"Macro("GO TO 10")"#], &[]);
}

#[test]
fn v14_do_is_a_keyword() {
    check("DO1", &[r#"Macro("DO1")"#], &[]);
}

#[test]
fn v15_d_zero_one_is_a_word() {
    check("D01", &[r#"Word(D,1,"D01")"#], &[]);
}

#[test]
fn v16_word_with_macro_variable() {
    check("X-#100", &[r#"Word(X,"-#100","X-#100")"#], &[]);
}

#[test]
fn v17_word_with_bracketed_expression() {
    check("X[#1+2]", &[r#"Word(X,"[#1+2]","X[#1+2]")"#], &[]);
}

#[test]
fn v18_letters_without_value() {
    check("ABC", &[r#"Other("ABC")"#], &["word-no-value"]);
}

#[test]
fn v19_fractional_block_number_is_a_word() {
    check("N1.5", &[r#"Word(N,1.5,"N1.5")"#], &[]);
}

#[test]
fn v20_unexpected_character() {
    check("@", &[r#"Other("@")"#], &["unexpected-char"]);
}

#[test]
fn v21_tab_is_whitespace() {
    check(
        "X1\tY2",
        &[r#"Word(X,1,"X1")"#, r#"Space("\t")"#, r#"Word(Y,2,"Y2")"#],
        &[],
    );
}

#[test]
fn v22_nested_brackets_in_macro() {
    check(
        "#1=[#2+[#3]] ;c",
        &[
            r##"Macro("#1=[#2+[#3]]")"##,
            r#"Space(" ")"#,
            r#"Comment(";c")"#,
        ],
        &[],
    );
}

#[test]
fn v23_unclosed_bracket_runs_to_end_of_line() {
    check("X[#1", &[r#"Word(X,"[#1","X[#1")"#], &[]);
}

// --- Section 2: character classes ---------------------------------------------

#[test]
fn l_2_1_ascii_whitespace() {
    check(
        "X1 \t\u{b}\u{c}Y2",
        &[
            r#"Word(X,1,"X1")"#,
            r#"Space(" \t\u{b}\u{c}")"#,
            r#"Word(Y,2,"Y2")"#,
        ],
        &[],
    );
    // No-break space is not whitespace in nclex (a deviation from the reference).
    check(
        "X\u{a0}1",
        &[r#"Other("X")"#, r#"Other("\u{a0}")"#, r#"Other("1")"#],
        &["word-no-value", "unexpected-char", "unexpected-char"],
    );
}

#[test]
fn l_2_2_non_ascii_characters_are_unexpected() {
    check(
        "X1 \u{e9}\u{4e2d}",
        &[
            r#"Word(X,1,"X1")"#,
            r#"Space(" ")"#,
            r#"Other("é")"#,
            r#"Other("中")"#,
        ],
        &["unexpected-char", "unexpected-char"],
    );
}

// --- Section 4: rules ---------------------------------------------------------

#[test]
fn l_4_2_semicolon_comments_can_be_disabled() {
    let dialect = Dialect::generic_iso().with_semicolon_comments(false);
    assert_eq!(
        lex_in(&dialect, "X1;"),
        (
            to_strings(&[r#"Word(X,1,"X1")"#, r#"Other(";")"#]),
            vec!["unexpected-char"]
        )
    );
}

#[test]
fn l_4_3_parentheses_are_not_comments_in_siemens_iso() {
    assert_eq!(
        lex_in(&Dialect::siemens_iso(), "(c) X1 ;c (d)"),
        (
            to_strings(&[
                r#"Other("(")"#,
                r#"Other("c")"#,
                r#"Other(")")"#,
                r#"Space(" ")"#,
                r#"Word(X,1,"X1")"#,
                r#"Space(" ")"#,
                r#"Comment(";c (d)")"#,
            ]),
            vec!["unexpected-char", "word-no-value", "unexpected-char"]
        )
    );
}

#[test]
fn l_4_3_comments_do_not_nest() {
    check(
        "((a)b)",
        &[r#"Comment("((a)")"#, r#"Other("b")"#, r#"Other(")")"#],
        &["word-no-value", "unexpected-char"],
    );
}

#[test]
fn l_4_4_skip_marks_before_content() {
    check(
        "//X1",
        &[r#"Skip("/")"#, r#"Skip("/")"#, r#"Word(X,1,"X1")"#],
        &[],
    );
    check(
        "/12",
        &[r#"Skip("/1")"#, r#"Other("2")"#],
        &["unexpected-char"],
    );
    check(
        " / X1",
        &[
            r#"Space(" ")"#,
            r#"Skip("/")"#,
            r#"Space(" ")"#,
            r#"Word(X,1,"X1")"#,
        ],
        &[],
    );
}

#[test]
fn l_4_4_a_comment_is_content() {
    check(
        "(a)/1",
        &[r#"Comment("(a)")"#, r#"Other("/")"#, r#"Other("1")"#],
        &["unexpected-char", "unexpected-char"],
    );
}

#[test]
fn l_4_4_a_bad_hash_is_content() {
    // Deviation from the reference, which reads the `/` as block skip (Q3).
    check(
        "# /1",
        &[
            r##"Other("#")"##,
            r#"Space(" ")"#,
            r#"Other("/")"#,
            r#"Other("1")"#,
        ],
        &["bad-macro", "unexpected-char", "unexpected-char"],
    );
}

#[test]
fn l_4_4_dialect_without_block_skip() {
    let dialect = Dialect::generic_iso().with_skip_mark(None).unwrap();
    assert_eq!(
        lex_in(&dialect, "/X1"),
        (
            to_strings(&[r#"Other("/")"#, r#"Word(X,1,"X1")"#]),
            vec!["unexpected-char"]
        )
    );
}

#[test]
fn l_4_5_custom_program_delimiters() {
    let dialect = Dialect::generic_iso()
        .with_program_delimiters(['%', '$'])
        .unwrap();
    assert_eq!(
        lex_in(&dialect, "$%"),
        (
            to_strings(&[r#"Delimiter("$")"#, r#"Delimiter("%")"#]),
            vec![]
        )
    );
}

#[test]
fn l_4_6_macro_variable_without_assignment() {
    check(
        "#1 X1",
        &[r##"Macro("#1")"##, r#"Space(" ")"#, r#"Word(X,1,"X1")"#],
        &[],
    );
}

#[test]
fn l_4_6_assignment_leaves_trailing_space() {
    check("#1 = ", &[r##"Macro("#1 =")"##, r#"Space(" ")"#], &[]);
    check("#1=1(c)", &[r##"Macro("#1=1")"##, r#"Comment("(c)")"#], &[]);
}

#[test]
fn l_4_6_bracketed_variable() {
    check(
        "#[#1]=5 (c)",
        &[
            r##"Macro("#[#1]=5")"##,
            r#"Space(" ")"#,
            r#"Comment("(c)")"#,
        ],
        &[],
    );
}

#[test]
fn l_4_6_brackets_hide_comment_starts() {
    check("#1=[1;2]", &[r##"Macro("#1=[1;2]")"##], &[]);
}

#[test]
fn l_4_7_keywords_ignore_case_and_spacing() {
    check("goto10", &[r#"Macro("goto10")"#], &[]);
    check("GO  TO5", &[r#"Macro("GO  TO5")"#], &[]);
    check("END", &[r#"Macro("END")"#], &[]);
    check("END ", &[r#"Macro("END")"#, r#"Space(" ")"#], &[]);
    check("WHILE[#1LT3]DO1", &[r#"Macro("WHILE[#1LT3]DO1")"#], &[]);
    check(
        "IF [#1 EQ 1] THEN #2=1 ;x",
        &[
            r#"Macro("IF [#1 EQ 1] THEN #2=1")"#,
            r#"Space(" ")"#,
            r#"Comment(";x")"#,
        ],
        &[],
    );
}

#[test]
fn v28_wh_is_the_short_form_of_while() {
    check(
        "WH [ #100 LT 6 ] DO1 (c)",
        &[
            r#"Macro("WH [ #100 LT 6 ] DO1")"#,
            r#"Space(" ")"#,
            r#"Comment("(c)")"#,
        ],
        &[],
    );
    for name in Dialect::BUILT_IN {
        let dialect = Dialect::built_in(name).unwrap();
        for line in ["WH[#1LT5]DO1", "wh \t[#1LT5]DO1", "WH[#1"] {
            let (tokens, codes) = lex_in(&dialect, line);
            assert_eq!(tokens, [format!("Macro({line:?})")], "{name}");
            assert!(codes.is_empty(), "{name}: {codes:?}");
        }
    }
}

#[test]
fn l_4_7_wh_needs_a_bracket() {
    let haas = Dialect::haas_mill();
    for line in [
        "WH", "WH ", "WH #1", "WH#1", "WHX[#1]", "WHIL[#1]", "WH DO1", "WH([#1])",
    ] {
        let first = tokens(line, &haas).next().unwrap();
        assert_eq!(first.kind(), nclex::lex::TokenKind::Other, "{line:?}");
        assert_eq!(
            first.diagnostic().map(|d| d.code()),
            Some(DiagnosticCode::WordNoValue),
            "{line:?}"
        );
    }
    // With a value, `W` and `H` are words, as they were.
    check("W1.H2", &[r#"Word(W,1,"W1.")"#, r#"Word(H,2,"H2")"#], &[]);
}

#[test]
fn l_4_7_keyword_needs_a_following_digit_bracket_space_or_hash() {
    check("DOX", &[r#"Other("DOX")"#], &["word-no-value"]);
}

#[test]
fn l_4_8_space_between_letter_and_number() {
    check("X 1", &[r#"Word(X,1,"X 1")"#], &[]);
    check("X -1", &[r#"Word(X,-1,"X -1")"#], &[]);
}

#[test]
fn l_4_8_lower_case_addresses() {
    check("x1", &[r#"Word(X,1,"x1")"#], &[]);
}

#[test]
fn l_4_8_a_number_ends_at_its_first_point() {
    check(
        "X1.5.5",
        &[r#"Word(X,1.5,"X1.5")"#, r#"Other(".")"#, r#"Other("5")"#],
        &["unexpected-char", "unexpected-char"],
    );
}

#[test]
fn l_4_9_signed_bracketed_expression() {
    check("X-[1]", &[r#"Word(X,"-[1]","X-[1]")"#], &[]);
}

#[test]
fn l_4_10_a_letter_run_absorbs_following_letters() {
    check(
        "AX1",
        &[r#"Other("AX")"#, r#"Other("1")"#],
        &["word-no-value", "unexpected-char"],
    );
}

#[test]
fn l_4_10_letter_before_a_bad_value() {
    check(
        "X#",
        &[r#"Other("X")"#, r##"Other("#")"##],
        &["word-no-value", "bad-macro"],
    );
    check(
        "X-#",
        &[r#"Other("X")"#, r#"Other("-")"#, r##"Other("#")"##],
        &["word-no-value", "unexpected-char", "bad-macro"],
    );
    check(
        "X+",
        &[r#"Other("X")"#, r#"Other("+")"#],
        &["word-no-value", "unexpected-char"],
    );
}

// --- Section 5: values ----------------------------------------------------------

#[test]
fn l_5_2_number_out_of_range() {
    check(
        "X1234567890123456789",
        &[r#"Word(X,!1234567890123456789,"X1234567890123456789")"#],
        &["number-out-of-range"],
    );
    check(
        "X -0.0000000000000000001",
        &[r#"Word(X,!-0.0000000000000000001,"X -0.0000000000000000001")"#],
        &["number-out-of-range"],
    );
}

// --- Section 7: diagnostics -----------------------------------------------------

#[test]
fn diagnostics_carry_the_token_span() {
    let dialect = Dialect::fanuc_mill();
    let found: Vec<_> = tokens("G1 ABC @", &dialect)
        .filter_map(|t| t.diagnostic())
        .map(|d| (d.code(), d.span(), d.severity()))
        .collect();
    assert_eq!(
        found,
        [
            (DiagnosticCode::WordNoValue, 3..6, Severity::Warning),
            (DiagnosticCode::UnexpectedChar, 7..8, Severity::Warning),
        ]
    );
}

#[test]
fn diagnostic_codes_are_stable() {
    let codes = [
        (DiagnosticCode::UnclosedComment, "unclosed-comment"),
        (DiagnosticCode::BadMacro, "bad-macro"),
        (DiagnosticCode::WordNoValue, "word-no-value"),
        (DiagnosticCode::UnexpectedChar, "unexpected-char"),
        (DiagnosticCode::NumberOutOfRange, "number-out-of-range"),
    ];
    for (code, text) in codes {
        assert_eq!(code.as_str(), text);
        assert_eq!(code.to_string(), text);
        assert_eq!(text.parse::<DiagnosticCode>(), Ok(code));
        assert_eq!(code.severity(), Severity::Warning);
        assert_ne!(code.description(), "");
    }
    assert!("no-such-code".parse::<DiagnosticCode>().is_err());
}

#[test]
fn severities_rank_error_warning_info_and_no_others() {
    // § 7: three severities, in this order of rank.
    assert!(Severity::Info < Severity::Warning && Severity::Warning < Severity::Error);
    // No others: a match needs no wildcard arm.
    let name = |severity: Severity| match severity {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Error => "error",
    };
    for severity in [Severity::Info, Severity::Warning, Severity::Error] {
        assert_eq!(severity.as_str(), name(severity));
        assert_eq!(severity.to_string(), name(severity));
    }
}

#[test]
fn token_spans_cover_the_line() {
    let dialect = Dialect::fanuc_mill();
    let spans: Vec<_> = tokens("G1 X2", &dialect).map(|t| t.span()).collect();
    assert_eq!(spans, [0..2, 2..3, 3..5]);
}

#[test]
fn empty_line_has_no_tokens() {
    check("", &[], &[]);
}
