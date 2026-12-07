//! Dialect inputs to the lexer (lexical specification, section 3).

use nclex::dialect::{Dialect, DialectErrorKind};

fn lexical(d: &Dialect) -> (bool, bool, Option<char>, Vec<char>, char) {
    (
        d.paren_comments(),
        d.semicolon_comments(),
        d.skip_mark(),
        d.program_delimiters().collect(),
        d.block_address(),
    )
}

#[test]
fn built_in_dialects_have_the_specified_values() {
    let iso = (true, true, Some('/'), vec!['%'], 'N');
    for (dialect, name) in [
        (Dialect::fanuc_mill(), "fanuc-mill"),
        (Dialect::fanuc_turn(), "fanuc-turn"),
        (Dialect::haas_mill(), "haas-mill"),
        (Dialect::generic_iso(), "generic-iso"),
    ] {
        assert_eq!(dialect.name(), name);
        assert_eq!(lexical(&dialect), iso, "{name}");
    }
    let siemens = Dialect::siemens_iso();
    assert_eq!(siemens.name(), "siemens-iso");
    assert_eq!(lexical(&siemens), (false, true, Some('/'), vec!['%'], 'N'));
}

#[test]
fn built_in_dialects_are_found_by_name() {
    assert_eq!(Dialect::BUILT_IN.len(), 5);
    for name in Dialect::BUILT_IN {
        assert_eq!(
            Dialect::built_in(name)
                .map(|d| d.name().to_owned())
                .as_deref(),
            Some(name)
        );
    }
    assert_eq!(Dialect::built_in("haas-mill"), Some(Dialect::haas_mill()));
    assert_eq!(Dialect::built_in("Haas-Mill"), None);
    assert_eq!(Dialect::built_in("heidenhain"), None);
}

#[test]
fn custom_dialects_start_from_generic_iso() {
    let custom = Dialect::new("shop").unwrap();
    assert_eq!(custom.name(), "shop");
    assert_eq!(lexical(&custom), lexical(&Dialect::generic_iso()));
}

#[test]
fn custom_dialects_change_each_input() {
    let custom = Dialect::new("shop")
        .unwrap()
        .with_paren_comments(false)
        .with_semicolon_comments(false)
        .with_skip_mark(None)
        .unwrap()
        .with_program_delimiters(['%', '$'])
        .unwrap()
        .with_block_address('n')
        .unwrap();
    assert_eq!(lexical(&custom), (false, false, None, vec!['$', '%'], 'N'));
    assert!(custom.is_program_delimiter('$'));
    assert!(!custom.is_program_delimiter('/'));
}

#[test]
fn marks_must_be_free_ascii_punctuation() {
    for mark in [
        'a', 'Z', '7', ' ', '#', '[', ']', '+', '-', '.', '(', ')', ';', '\u{00a7}',
    ] {
        let skip = Dialect::new("x")
            .unwrap()
            .with_skip_mark(Some(mark))
            .unwrap_err();
        assert_eq!(skip.kind(), DialectErrorKind::InvalidMark(mark), "{mark:?}");
        let delimiter = Dialect::new("x")
            .unwrap()
            .with_program_delimiters([mark])
            .unwrap_err();
        assert_eq!(
            delimiter.kind(),
            DialectErrorKind::InvalidMark(mark),
            "{mark:?}"
        );
    }
    assert!(
        Dialect::new("x")
            .unwrap()
            .with_skip_mark(Some('\\'))
            .is_ok()
    );
}

#[test]
fn the_skip_mark_is_not_a_delimiter() {
    let error = Dialect::new("x")
        .unwrap()
        .with_program_delimiters(['/'])
        .unwrap_err();
    assert_eq!(error.kind(), DialectErrorKind::ConflictingMark('/'));
    let error = Dialect::new("x")
        .unwrap()
        .with_skip_mark(Some('%'))
        .unwrap_err();
    assert_eq!(error.kind(), DialectErrorKind::ConflictingMark('%'));
}

#[test]
fn the_block_address_is_a_letter() {
    for address in ['1', '/', ' ', '\u{00e9}'] {
        let error = Dialect::new("x")
            .unwrap()
            .with_block_address(address)
            .unwrap_err();
        assert_eq!(error.kind(), DialectErrorKind::InvalidAddress(address));
    }
}

// --- Axes, read by the line facts (section 6) ---------------------------------

fn axes(d: &Dialect) -> String {
    d.axes().collect()
}

#[test]
fn built_in_dialects_have_the_specified_axes() {
    assert_eq!(axes(&Dialect::fanuc_mill()), "XYZABC");
    assert_eq!(axes(&Dialect::haas_mill()), "XYZABC");
    assert_eq!(axes(&Dialect::siemens_iso()), "XYZABC");
    assert_eq!(axes(&Dialect::fanuc_turn()), "XYZBCUW");
    assert_eq!(axes(&Dialect::generic_iso()), "XYZABCUVW");
}

#[test]
fn axes_are_letters_kept_in_upper_case_and_conventional_order() {
    let dialect = Dialect::new("x")
        .unwrap()
        .with_axes(['q', 'X', 'E', 'a'])
        .unwrap();
    assert_eq!(axes(&dialect), "XAEQ");
    assert!(dialect.is_axis('x'));
    assert!(dialect.is_axis('Q'));
    assert!(!dialect.is_axis('Y'));
    assert!(!dialect.is_axis('\u{00e9}'));
    assert_eq!(axes(&Dialect::new("x").unwrap().with_axes([]).unwrap()), "");
}

#[test]
fn an_axis_is_a_letter() {
    for address in ['1', '/', ' ', '\u{00e9}'] {
        let error = Dialect::new("x")
            .unwrap()
            .with_axes(['X', address])
            .unwrap_err();
        assert_eq!(error.kind(), DialectErrorKind::InvalidAxis(address));
        assert!(error.to_string().contains("axis"), "{error}");
    }
}
