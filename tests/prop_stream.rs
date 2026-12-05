//! A reader yields the lines and tokens of the whole decoded text, however the
//! input is cut into reads (streaming specification, R-2), for generated input.

use std::io::BufReader;

use nclex::dialect::Dialect;
use nclex::lex::{Token, tokens};
use nclex::stream::Reader;
use nclex::text::{Encoding, decode, lines};
use proptest::prelude::*;

/// Text dense in terminators and lexical rules, or any text at all.
fn texts() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => "[GXN0-9 .;()/\\r\\n\u{e9}\u{4e2d}]{0,120}",
        1 => any::<String>(),
    ]
}

fn compare(
    mut reader: Reader<impl std::io::BufRead>,
    text: &str,
    dialect: &Dialect,
) -> Result<(), TestCaseError> {
    let mut expected = lines(text);
    while let Some(line) = reader.next_line() {
        let line = line.unwrap();
        let want = expected.next().unwrap();
        prop_assert_eq!(line.start(), want.start() as u64);
        prop_assert_eq!(line.text(), want.text());
        let actual: Vec<Token<'_>> = line.tokens().collect();
        let wanted: Vec<Token<'_>> = tokens(want.content(), dialect).collect();
        prop_assert_eq!(actual, wanted);
    }
    prop_assert!(expected.next().is_none());
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn utf8_streams_are_read_as_the_whole_text(text in texts(), capacity in 1_usize..9) {
        let dialect = Dialect::fanuc_mill();
        let reader = Reader::new(BufReader::with_capacity(capacity, text.as_bytes()), dialect.clone());
        compare(reader, &text, &dialect)?;
    }

    #[test]
    fn latin1_streams_are_read_as_the_whole_text(
        bytes in prop::collection::vec(prop_oneof![any::<u8>(), Just(b'\r'), Just(b'\n')], 0..120),
        capacity in 1_usize..9,
    ) {
        let text: String = bytes.iter().map(|&b| char::from(b)).collect();
        let dialect = Dialect::siemens_iso();
        let reader = Reader::new(BufReader::with_capacity(capacity, &bytes[..]), dialect.clone())
            .with_encoding(Encoding::Latin1);
        compare(reader, &text, &dialect)?;
    }

    #[test]
    fn valid_utf8_decodes_to_itself(text in texts()) {
        let decoded = decode(text.as_bytes());
        prop_assert_eq!(decoded.text(), text.as_str());
        prop_assert_eq!(decoded.encoding(), Encoding::Utf8);
    }

    #[test]
    fn any_bytes_decode(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
        let decoded = decode(&bytes);
        match decoded.encoding() {
            Encoding::Latin1 => {
                let latin1: String = bytes.iter().map(|&b| char::from(b)).collect();
                prop_assert_eq!(decoded.text(), latin1.as_str());
            }
            Encoding::Cp1251 => prop_assert_eq!(decoded.text().chars().count(), bytes.len()),
            Encoding::Utf8 => prop_assert!(decoded.had_bom() || std::str::from_utf8(&bytes).is_ok()),
            other => prop_assert!(false, "{:?}", other),
        }
    }
}
