//! Lexing never panics and never loses a byte (goals G1, G2); decimals that
//! parse print back to the same value (L-5.3).
#![no_main]

use libfuzzer_sys::fuzz_target;
use nclex::dialect::Dialect;
use nclex::lex::tokens;
use nclex::number::Decimal;
use nclex::text::lines;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let named = Dialect::fanuc_mill()
        .with_variable_names(["_OFSX", "_OFS", "X", "LOW_RNG"])
        .unwrap();
    for dialect in [Dialect::fanuc_mill(), Dialect::siemens_iso(), named] {
        let mut rebuilt = String::with_capacity(text.len());
        for line in lines(text) {
            let mut end = 0;
            for token in tokens(line.content(), &dialect) {
                assert_eq!(token.span().start, end);
                assert!(!token.text().is_empty());
                end = token.span().end;
                rebuilt.push_str(token.text());
            }
            assert_eq!(end, line.content().len());
            rebuilt.push_str(line.terminator());
        }
        assert_eq!(rebuilt, text);
    }
    if let Ok(value) = text.parse::<Decimal>() {
        let back: Decimal = value.to_string().parse().unwrap();
        assert_eq!(
            (back.mantissa(), back.scale()),
            (value.mantissa(), value.scale())
        );
    }
});
