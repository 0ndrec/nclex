//! The program store (program specification, sections 1–4).

use nclex::dialect::Dialect;
use nclex::lex::{LineFacts, Token, tokens};
use nclex::program::Program;
use nclex::text::lines;

/// The corpus, and texts at the edges of line splitting.
fn sources() -> Vec<String> {
    let mut sources: Vec<String> = [
        "",
        "\n",
        "\r\n",
        "\r",
        "\n\n",
        "\r\r\n\n",
        "M30",
        "M30\n",
        "G0 X1\r\nG1 Y2\rG2 Z3\nM30",
        "%\nO1000 (PART)\n/N10 G90 G54 ; set up\nN20 #1=[#2+1]\n@ X\n%\n",
        "(unclosed\n\tX1  Y2\t\n",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    for name in [
        "5axis_ac", "broken", "endings", "macro_b", "pocket", "turn_g71",
    ] {
        let path = format!("{}/corpus/{name}.nc", env!("CARGO_MANIFEST_DIR"));
        sources.push(String::from_utf8(std::fs::read(path).unwrap()).unwrap());
    }
    sources
}

fn dialects() -> [Dialect; 3] {
    [
        Dialect::fanuc_mill(),
        Dialect::siemens_iso(),
        Dialect::fanuc_turn(),
    ]
}

#[test]
fn p1_a_program_owns_its_source_and_dialect() {
    let program = Program::new("G0 X1\nM30\n", Dialect::siemens_iso()).unwrap();
    assert_eq!(program.source(), "G0 X1\nM30\n");
    assert_eq!(program.dialect(), &Dialect::siemens_iso());
    let owned = Program::new(String::from("M30"), Dialect::default()).unwrap();
    assert_eq!(owned.source(), "M30");
}

#[test]
fn p2_1_lines_are_those_of_text_lines() {
    for source in sources() {
        let program = Program::new(source.as_str(), Dialect::fanuc_mill()).unwrap();
        let expected: Vec<_> = lines(&source).collect();
        assert_eq!(program.line_count(), expected.len(), "{source:?}");
        assert_eq!(program.lines().len(), expected.len());
        for (index, (line, reference)) in program.lines().zip(&expected).enumerate() {
            assert_eq!(line.index(), index);
            assert_eq!(
                line.content(),
                reference.content(),
                "{source:?} line {index}"
            );
            assert_eq!(
                line.terminator(),
                reference.terminator(),
                "{source:?} line {index}"
            );
            assert_eq!(line.text(), reference.text());
            assert_eq!(line.start(), reference.start());
            assert_eq!(line.span(), reference.start()..reference.end());
        }
        let joined: String = program.lines().map(|line| line.text()).collect();
        assert_eq!(joined, source);
    }
}

#[test]
fn p2_1_the_empty_program_is_one_empty_line() {
    let program = Program::new("", Dialect::default()).unwrap();
    assert_eq!(program.line_count(), 1);
    let line = program.line(0).unwrap();
    assert_eq!(
        (line.content(), line.terminator(), line.start()),
        ("", "", 0)
    );
    assert_eq!(line.tokens().count(), 0);
    assert_eq!(program.token_count(), 0);
}

#[test]
fn p2_2_lines_by_index() {
    let program = Program::new("A\nB\r\nC", Dialect::default()).unwrap();
    let contents: Vec<_> = (0..4)
        .map(|i| program.line(i).map(|line| line.content()))
        .collect();
    assert_eq!(contents, [Some("A"), Some("B"), Some("C"), None]);
    let backwards: Vec<_> = program.lines().rev().map(|line| line.content()).collect();
    assert_eq!(backwards, ["C", "B", "A"]);
}

#[test]
fn p2_3_lines_by_offset() {
    let source = "A1\r\nB2\nC3";
    let program = Program::new(source, Dialect::default()).unwrap();
    let found: Vec<_> = (0..=source.len() + 1)
        .map(|offset| program.line_at(offset).map(|line| line.index()))
        .collect();
    assert_eq!(
        found,
        [
            Some(0), // A
            Some(0), // 1
            Some(0), // \r
            Some(0), // \n
            Some(1), // B
            Some(1), // 2
            Some(1), // \n
            Some(2), // C
            Some(2), // 3
            Some(2), // the end of the text
            None,
        ]
    );
    let ends_with_terminator = Program::new("A\n", Dialect::default()).unwrap();
    assert_eq!(ends_with_terminator.line_at(2).map(|l| l.index()), Some(0));
}

#[test]
fn p3_1_tokens_are_those_of_lex_tokens() {
    for dialect in dialects() {
        for source in sources() {
            let program = Program::new(source.as_str(), dialect.clone()).unwrap();
            let mut total = 0;
            for (line, reference) in program.lines().zip(lines(&source)) {
                let expected: Vec<Token<'_>> = tokens(reference.content(), &dialect).collect();
                let actual: Vec<Token<'_>> = line.tokens().collect();
                assert_eq!(
                    actual,
                    expected,
                    "{} {:?}",
                    dialect.name(),
                    reference.content()
                );
                assert_eq!(line.tokens().count(), expected.len());
                assert_eq!(line.token_count(), expected.len());
                assert_eq!(
                    line.facts(),
                    LineFacts::of(expected.iter().copied(), &dialect)
                );
                total += expected.len();
            }
            assert_eq!(program.token_count(), total, "P-3.2");
        }
    }
}

#[test]
fn p3_1_token_texts_borrow_the_program_source() {
    let program = Program::new("X-#100 Y[#1+2] Z1234567890123456789", Dialect::default()).unwrap();
    let line = program.line(0).unwrap();
    let source = program.source().as_bytes().as_ptr_range();
    for token in line.tokens() {
        assert!(source.contains(&token.text().as_ptr()), "{token:?}");
    }
}

#[test]
fn p4_programs_are_send_sync_and_static() {
    fn check<T: Send + Sync + 'static>() {}
    check::<Program>();
}
