//! Line facts: kind, block number and block skip (lexical specification,
//! section 6, vectors V1–V23 and F1–F27).

use nclex::dialect::Dialect;
use nclex::lex::{LineFacts, LineKind, facts, tokens};

/// The block-skip column of the vectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Skip {
    /// Not skipped.
    No,
    /// A skip mark without a level.
    Mark,
    /// A skip mark with a level.
    Level(u8),
}

use Skip::{Level, Mark};

const NO_SKIP: Skip = Skip::No;
const SKIP: Skip = Mark;

/// The facts of `line` as `(kind, block number, skip)`.
fn facts_in(dialect: &Dialect, line: &str) -> (&'static str, Option<i64>, Skip) {
    let f = facts(line, dialect);
    assert_eq!(
        f,
        LineFacts::of(tokens(line, dialect), dialect),
        "facts() is LineFacts::of(tokens())"
    );
    assert_eq!(f.is_skipped(), f.skip().is_some());
    let skip = match f.skip() {
        None => Skip::No,
        Some(skip) => skip.level().map_or(Mark, Level),
    };
    (f.kind().as_str(), f.block_number(), skip)
}

#[track_caller]
fn check_in(dialect: &Dialect, line: &str, kind: &str, block: Option<i64>, skip: Skip) {
    assert_eq!(
        facts_in(dialect, line),
        (kind, block, skip),
        "{} {line:?}",
        dialect.name()
    );
}

#[track_caller]
fn check(line: &str, kind: &str, block: Option<i64>, skip: Skip) {
    check_in(&Dialect::fanuc_mill(), line, kind, block, skip);
}

// --- Vectors V1–V23: the kind and block columns ------------------------------

#[test]
fn token_vectors_have_the_specified_facts() {
    check("N10 G01 X-1.5 Y.5 Z 2. F300", "motion", Some(10), NO_SKIP); // V1
    check("X+.5 Y010.500", "motion", None, NO_SKIP); // V2
    check("G1X1", "motion", None, NO_SKIP); // V3
    check("(unclosed", "comment", None, NO_SKIP); // V4
    check("X1 ; note (x)", "motion", None, NO_SKIP); // V5
    check("/N10 X1", "motion", Some(10), SKIP); // V6
    check("/3 X1", "motion", None, Level(3)); // V7
    check("X1 /2", "motion", None, NO_SKIP); // V8
    check("%", "header", None, NO_SKIP); // V9
    check("#100=#101+1 (c)", "other", None, NO_SKIP); // V10
    check("#", "other", None, NO_SKIP); // V11
    check("IF[#1GT0]GOTO10", "other", None, NO_SKIP); // V12
    check("GO TO 10", "other", None, NO_SKIP); // V13
    check("DO1", "other", None, NO_SKIP); // V14
    check("D01", "other", None, NO_SKIP); // V15
    check("X-#100", "motion", None, NO_SKIP); // V16
    check("X[#1+2]", "motion", None, NO_SKIP); // V17
    check("ABC", "other", None, NO_SKIP); // V18
    check("N1.5", "other", None, NO_SKIP); // V19
    check("@", "other", None, NO_SKIP); // V20
    check("X1\tY2", "motion", None, NO_SKIP); // V21
    check("#1=[#2+[#3]] ;c", "other", None, NO_SKIP); // V22
    check("X[#1", "motion", None, NO_SKIP); // V23
}

// --- Vectors F1–F27 -----------------------------------------------------------

#[test]
fn f01_f02_lines_of_spaces_are_blank() {
    check("", "blank", None, NO_SKIP);
    check("  \t", "blank", None, NO_SKIP);
}

#[test]
fn f03_a_lone_skip_mark_is_other_and_skipped() {
    check("/", "other", None, SKIP);
}

#[test]
fn f04_to_f08_lines_without_words() {
    check("N10", "other", Some(10), NO_SKIP);
    check("N10 (c)", "comment", Some(10), NO_SKIP);
    check("N10 ;c", "comment", Some(10), NO_SKIP);
    check("N10 #1=2 (c)", "other", Some(10), NO_SKIP);
    check("N10 @", "other", Some(10), NO_SKIP);
}

#[test]
fn f09_to_f12_headers() {
    check("O1000 (PART)", "header", None, NO_SKIP);
    check("N5 O1000", "header", Some(5), NO_SKIP);
    check("% (x)", "header", None, NO_SKIP);
    check("O1 X1", "motion", None, NO_SKIP);
}

#[test]
fn f13_to_f16_block_numbers() {
    check("N10 N20 X1", "motion", Some(10), NO_SKIP);
    check("N-5 X1", "motion", Some(-5), NO_SKIP);
    check("N#1 X1", "motion", None, NO_SKIP);
    check("N2. G1.0", "motion", Some(2), NO_SKIP);
}

#[test]
fn f17_to_f23_motion_prep_mcode_and_other() {
    check("g0", "motion", None, NO_SKIP);
    check("x1", "motion", None, NO_SKIP);
    check("G04 P1", "prep", None, NO_SKIP);
    check("G#1", "prep", None, NO_SKIP);
    check("T1 M06", "mcode", None, NO_SKIP);
    check("S1000", "other", None, NO_SKIP);
    check("U1", "other", None, NO_SKIP);
}

/// L-6.3: a `G` word is motion when its code has a motion effect in the
/// dialect, not by its number.
#[test]
fn motion_codes_come_from_the_dialect() {
    use nclex::dialect::Code;
    use nclex::modal::{Effect, Motion};

    let linear = Code::new()
        .with_effect(Effect::Motion(Motion::Linear))
        .unwrap();
    let shop = Dialect::new("shop")
        .unwrap()
        .with_code('G', "1".parse().unwrap(), Code::new())
        .and_then(|d| d.with_code('G', "101".parse().unwrap(), linear))
        .unwrap();
    check_in(&shop, "G101", "motion", None, NO_SKIP);
    check_in(&shop, "G1", "prep", None, NO_SKIP);
    check_in(&shop, "G0", "motion", None, NO_SKIP);
    // A cycle is not one of the four motions.
    check_in(&shop, "G81", "prep", None, NO_SKIP);
}

#[test]
fn f24_axes_come_from_the_dialect() {
    check_in(&Dialect::fanuc_turn(), "U1", "motion", None, NO_SKIP);
    let rotary = Dialect::new("rotary").unwrap().with_axes(['Q']).unwrap();
    check_in(&rotary, "Q90", "motion", None, NO_SKIP);
    check_in(&rotary, "X1", "other", None, NO_SKIP);
}

#[test]
fn f25_f26_the_first_skip_mark_gives_the_level() {
    check("/ /3 X1", "motion", None, SKIP);
    check("/3 /2 X1", "motion", None, Level(3));
}

#[test]
fn f27_without_paren_comments_a_parenthesis_is_other() {
    check_in(&Dialect::siemens_iso(), "(c)", "other", None, NO_SKIP);
}

// --- Rules ---------------------------------------------------------------------

#[test]
fn l6_1_the_block_address_comes_from_the_dialect() {
    let dialect = Dialect::new("blocks")
        .unwrap()
        .with_block_address('Q')
        .unwrap();
    check_in(&dialect, "Q7 N10 X1", "motion", Some(7), NO_SKIP);
    check_in(&dialect, "Q7", "other", Some(7), NO_SKIP);
}

#[test]
fn l6_1_numbers_out_of_range_give_no_block_number() {
    check("N1234567890123456789 X1", "motion", None, NO_SKIP);
    check(
        "N123456789012345678 X1",
        "motion",
        Some(123_456_789_012_345_678),
        NO_SKIP,
    );
}

#[test]
fn l6_2_the_skip_mark_comes_from_the_dialect() {
    let backslash = Dialect::new("b")
        .unwrap()
        .with_skip_mark(Some('\\'))
        .unwrap();
    check_in(&backslash, "\\2 X1", "motion", None, Level(2));
    check_in(&backslash, "/2 X1", "motion", None, NO_SKIP);
}

#[test]
fn line_kinds_have_stable_names() {
    let kinds = [
        (LineKind::Blank, "blank"),
        (LineKind::Header, "header"),
        (LineKind::Comment, "comment"),
        (LineKind::Motion, "motion"),
        (LineKind::Prep, "prep"),
        (LineKind::MCode, "mcode"),
        (LineKind::Other, "other"),
    ];
    for (kind, name) in kinds {
        assert_eq!(kind.as_str(), name);
        assert_eq!(kind.to_string(), name);
    }
}
