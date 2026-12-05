//! Streaming and decoding (streaming specification).

use std::borrow::Cow;
use std::io::{self, BufRead, BufReader, Read};

use nclex::dialect::Dialect;
use nclex::lex::{LineFacts, Token, tokens};
use nclex::stream::{ReadErrorKind, Reader};
use nclex::text::{Encoding, decode, lines};

/// The corpus, and texts at the edges of line splitting.
fn sources() -> Vec<String> {
    let mut sources: Vec<String> = [
        "",
        "\n",
        "\r",
        "\r\n",
        "\n\r",
        "\r\r\n\n",
        "M30",
        "M30\r",
        "G0 X1\r\nG1 Y2\rG2 Z3\nM30",
        "%\nO1000 (PART)\n/N10 G90 G54 ; set up\nN20 #1=[#2+1]\n@ X\n%\n",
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

/// Reads every line, checking it against `text::lines` and `lex::tokens` of
/// `expected` (R-2.1 to R-2.3).
#[track_caller]
fn check<R: BufRead>(mut reader: Reader<R>, expected: &str, dialect: &Dialect) {
    let reference: Vec<_> = lines(expected).collect();
    let mut index = 0;
    while let Some(line) = reader.next_line() {
        let line = line.unwrap();
        let want = reference[index];
        assert_eq!(line.index(), index as u64);
        assert_eq!(
            line.start(),
            want.start() as u64,
            "{expected:?} line {index}"
        );
        assert_eq!(line.content(), want.content(), "{expected:?} line {index}");
        assert_eq!(
            line.terminator(),
            want.terminator(),
            "{expected:?} line {index}"
        );
        assert_eq!(line.text(), want.text());
        let actual: Vec<Token<'_>> = line.tokens().collect();
        let wanted: Vec<Token<'_>> = tokens(want.content(), dialect).collect();
        assert_eq!(actual, wanted);
        assert_eq!(line.facts(), LineFacts::of(wanted.iter().copied(), dialect));
        index += 1;
    }
    assert_eq!(index, reference.len(), "{expected:?}");
    assert!(reader.next_line().is_none());
}

#[test]
fn r1_utf8_is_borrowed() {
    let decoded = decode("G0 X1 (\u{e9})\n".as_bytes());
    assert_eq!(decoded.text(), "G0 X1 (\u{e9})\n");
    assert_eq!(decoded.encoding(), Encoding::Utf8);
    assert!(!decoded.had_bom());
    assert!(matches!(decoded.into_text(), Cow::Borrowed(_)));
}

#[test]
fn r1_a_byte_order_mark_is_dropped_and_bad_bytes_replaced() {
    let decoded = decode(b"\xef\xbb\xbfG0\n");
    assert_eq!(
        (decoded.text(), decoded.encoding(), decoded.had_bom()),
        ("G0\n", Encoding::Utf8, true)
    );
    assert!(matches!(decoded.into_text(), Cow::Borrowed(_)));

    let decoded = decode(b"\xef\xbb\xbf(\xff\xe2\x82)\n");
    assert_eq!(decoded.text(), "(\u{fffd}\u{fffd})\n");
    assert_eq!(decoded.encoding(), Encoding::Utf8);
}

#[test]
fn r1_other_bytes_are_cp1251_or_latin1() {
    // (ПРИВЕТ) in Windows-1251.
    let decoded = decode(b"N10 (\xcf\xd0\xc8\xc2\xc5\xd2)\r\n");
    assert_eq!(
        decoded.text(),
        "N10 (\u{41f}\u{420}\u{418}\u{412}\u{415}\u{422})\r\n"
    );
    assert_eq!(decoded.encoding(), Encoding::Cp1251);
    assert!(!decoded.had_bom());

    // 0x98 is not defined in Windows-1251.
    let decoded = decode(b"(\x98\xe9)");
    assert_eq!(decoded.text(), "(\u{98}\u{e9})");
    assert_eq!(decoded.encoding(), Encoding::Latin1);
}

#[test]
fn r2_lines_and_tokens_are_those_of_the_whole_text() {
    for source in sources() {
        for dialect in [
            Dialect::fanuc_mill(),
            Dialect::siemens_iso(),
            Dialect::fanuc_turn(),
        ] {
            for capacity in [1, 2, 3, 4, 7, 8192] {
                let reader = Reader::new(
                    BufReader::with_capacity(capacity, source.as_bytes()),
                    dialect.clone(),
                );
                check(reader, &source, &dialect);
            }
        }
    }
}

#[test]
fn r2_an_empty_input_is_one_empty_line() {
    let mut reader = Reader::new(io::empty(), Dialect::default());
    let line = reader.next_line().unwrap().unwrap();
    assert_eq!((line.index(), line.start(), line.text()), (0, 0, ""));
    assert!(reader.next_line().is_none());
}

#[test]
fn r2_4_the_reader_decodes_with_its_encoding() {
    let utf8 = Reader::new(&b"\xef\xbb\xbfG0\r\nX1"[..], Dialect::default());
    check(utf8, "G0\r\nX1", &Dialect::default());

    let cp1251 = Reader::new(&b"(\xcf\xd0)\nX1\xe9\r"[..], Dialect::default())
        .with_encoding(Encoding::Cp1251);
    check(cp1251, "(\u{41f}\u{420})\nX1\u{439}\r", &Dialect::default());

    // A byte order mark means nothing to Latin-1.
    let latin1 = Reader::new(&b"\xef\xbb\xbfG0\n\x98"[..], Dialect::default())
        .with_encoding(Encoding::Latin1);
    check(latin1, "\u{ef}\u{bb}\u{bf}G0\n\u{98}", &Dialect::default());
}

#[test]
fn r3_1_invalid_utf8_is_an_error() {
    let mut reader = Reader::new(&b"G0\nX1 (\xcf)\nM30\n"[..], Dialect::default());
    assert_eq!(reader.next_line().unwrap().unwrap().content(), "G0");
    let error = reader.next_line().unwrap().unwrap_err();
    assert_eq!(error.kind(), ReadErrorKind::InvalidUtf8 { offset: 4 });
    assert_eq!(error.line(), 1);
    assert!(error.to_string().starts_with("invalid-utf8"), "{error}");
    assert!(reader.next_line().is_none(), "R-3.4");
}

#[test]
fn r3_2_lines_over_the_limit_are_errors() {
    let mut reader =
        Reader::new(&b"ABCDE\r\nABCDEF\nX"[..], Dialect::default()).with_max_line_len(5);
    assert_eq!(reader.next_line().unwrap().unwrap().text(), "ABCDE\r\n");
    let error = reader.next_line().unwrap().unwrap_err();
    assert_eq!(error.kind(), ReadErrorKind::LineTooLong { limit: 5 });
    assert_eq!(error.line(), 1);
    assert!(error.to_string().starts_with("line-too-long"), "{error}");
    assert!(reader.next_line().is_none(), "R-3.4");
}

/// Yields `data` in pieces, failing once with `error` before the piece at
/// `fail_at`.
struct Flaky {
    data: Vec<u8>,
    position: usize,
    fail_at: usize,
    error: Option<io::ErrorKind>,
}

impl Read for Flaky {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.position == self.fail_at {
            if let Some(kind) = self.error.take() {
                return Err(io::Error::new(kind, "flaky"));
            }
        }
        let end = (self.position + 2)
            .min(self.data.len())
            .min(self.position + buf.len());
        let piece = &self.data[self.position..end];
        buf[..piece.len()].copy_from_slice(piece);
        self.position = end;
        Ok(piece.len())
    }
}

#[test]
fn r3_3_input_errors_are_reported_and_interruptions_retried() {
    let text = "G0 X1\nG1 Y2\nM30\n";
    let interrupted = Flaky {
        data: text.into(),
        position: 0,
        fail_at: 6,
        error: Some(io::ErrorKind::Interrupted),
    };
    check(
        Reader::new(BufReader::with_capacity(2, interrupted), Dialect::default()),
        text,
        &Dialect::default(),
    );

    let broken = Flaky {
        data: text.into(),
        position: 0,
        fail_at: 8,
        error: Some(io::ErrorKind::ConnectionReset),
    };
    let mut reader = Reader::new(BufReader::with_capacity(2, broken), Dialect::default());
    assert_eq!(reader.next_line().unwrap().unwrap().content(), "G0 X1");
    let error = reader.next_line().unwrap().unwrap_err();
    assert_eq!(
        error.kind(),
        ReadErrorKind::Io {
            kind: io::ErrorKind::ConnectionReset
        }
    );
    assert_eq!(error.line(), 1);
    assert!(error.to_string().starts_with("io"), "{error}");
    let source = std::error::Error::source(&error).unwrap();
    assert_eq!(source.to_string(), "flaky");
    assert!(reader.next_line().is_none(), "R-3.4");
}

#[test]
fn r2_2_positions_count_decoded_bytes() {
    // Each Cyrillic letter is one byte in Windows-1251 and two in UTF-8.
    let mut reader =
        Reader::new(&b"(\xcf)\nX1\n"[..], Dialect::default()).with_encoding(Encoding::Cp1251);
    assert_eq!(reader.next_line().unwrap().unwrap().start(), 0);
    assert_eq!(reader.next_line().unwrap().unwrap().start(), 5);
}
