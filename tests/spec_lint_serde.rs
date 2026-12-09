//! Lint specification, N-2.6: a diagnostic with its program serialises to
//! nctab's fields.
#![cfg(all(feature = "lint", feature = "serde"))]

use nclex::dialect::Dialect;
use nclex::lint::{Lint, lint};
use nclex::program::Program;

fn program(source: &str) -> Program {
    Program::new(source, Dialect::fanuc_mill()).unwrap()
}

/// Every diagnostic of `source`, as compact JSON, in the order of lint.
fn json(source: &str) -> Vec<String> {
    let program = program(source);
    lint(&program)
        .diagnostics()
        .iter()
        .map(|d| serde_json::to_string(&d.in_program(&program)).unwrap())
        .collect()
}

#[test]
fn n2_6_nctabs_fields_in_nctabs_order() {
    assert_eq!(
        json("N10 G0 X1 X2\r\nM30\n"),
        [
            r#"{"line":0,"severity":"warning","code":"missing-delimiter","message":"program has no % delimiter line","block":null,"text":""}"#,
            r#"{"line":1,"severity":"error","code":"duplicate-address","message":"address X appears 2 times","block":10,"text":"N10 G0 X1 X2"}"#,
        ]
    );
}

#[test]
fn n2_6_the_block_number_of_the_line() {
    let blocks: Vec<_> = json("%\nN2. G0 Y1 Y2\nN-5 Z1 Z2\rN1.5 A1 A2\nN#1 B1 B2\n%\n")
        .iter()
        .map(|text| serde_json::from_str::<serde_json::Value>(text).unwrap())
        .map(|value| (value["line"].clone(), value["block"].clone()))
        .collect();
    assert_eq!(
        blocks,
        [
            (0.into(), serde_json::Value::Null),
            (2.into(), 2.into()),
            (3.into(), (-5).into()),
            (4.into(), serde_json::Value::Null),
            (5.into(), serde_json::Value::Null),
        ]
    );
}

#[test]
fn n2_6_the_first_block_number_and_text_as_written() {
    assert_eq!(
        json("%\nG0 X1 X2 (é)\nN10 N20 Y1 Y2\nM30\n%"),
        [
            r#"{"line":2,"severity":"error","code":"duplicate-address","message":"address X appears 2 times","block":null,"text":"G0 X1 X2 (é)"}"#,
            r#"{"line":3,"severity":"error","code":"duplicate-address","message":"address Y appears 2 times","block":10,"text":"N10 N20 Y1 Y2"}"#,
        ]
    );
}

#[test]
fn n2_6_a_block_number_out_of_range_is_null() {
    // nctab gives 99999999999999999999 (C-5).
    let text = &json("%\nN99999999999999999999 X1 X2\nM30\n%\n")[1];
    assert!(text.contains(r#""block":null"#), "{text}");
}

#[test]
fn n2_6_a_line_the_program_does_not_have() {
    let long = program("%\nG0\nG0\nX1 X2\nM30\n%\n");
    let short = program("%\n");
    let summary = Lint::new().only(["duplicate-address"]).run(&long);
    let text = serde_json::to_string(&summary.diagnostics()[0].in_program(&short)).unwrap();
    assert_eq!(
        text,
        r#"{"line":4,"severity":"error","code":"duplicate-address","message":"address X appears 2 times","block":null,"text":""}"#
    );
}
