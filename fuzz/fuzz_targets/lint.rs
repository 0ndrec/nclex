//! Lint never panics, whatever the text (feature `lint`). Its diagnostics are
//! about lines the program has, sorted as N-2.3 sorts them, counted as N-2.5
//! counts them, each with a code of the built-in rules; and choosing codes
//! (N-2.4) reports exactly the diagnostics of those codes.
//!
//! Input: a dialect byte, an arc tolerance byte, a selection byte, then the
//! source. Text that is not UTF-8 is decoded lossily.
#![no_main]

use libfuzzer_sys::fuzz_target;
use nclex::dialect::Dialect;
use nclex::lint::{Lint, Severity, lint};
use nclex::number::Decimal;
use nclex::program::Program;

fuzz_target!(|data: &[u8]| {
    let [dialect, tolerance, selection, source @ ..] = data else {
        return;
    };
    let dialect = match dialect % 5 {
        0 => Dialect::fanuc_mill(),
        1 => Dialect::fanuc_turn(),
        2 => Dialect::haas_mill(),
        3 => Dialect::siemens_iso(),
        _ => Dialect::generic_iso(),
    };
    // 0 to 0.255 in steps of 0.001, so that both arc rules' tolerances vary.
    let tolerance = Decimal::new(i64::from(*tolerance), 3).unwrap();
    let dialect = dialect
        .with_arc_tolerance(tolerance)
        .unwrap()
        .with_radius_tolerance(tolerance)
        .unwrap();
    let source = String::from_utf8_lossy(source).into_owned();
    let program = Program::new(source, dialect).unwrap();

    let summary = lint(&program);
    let found = summary.diagnostics();
    let codes: Vec<_> = Lint::new().codes().collect();
    for diagnostic in found {
        assert!(diagnostic.line().is_none_or(|line| line < program.line_count()));
        assert!(codes.contains(&diagnostic.code()), "{}", diagnostic.code());
        assert!(!diagnostic.message().is_empty());
    }
    // N-2.3: line, whole-program first; then errors first; then code.
    let key = |d: &nclex::lint::Diagnostic| {
        (
            d.line(),
            std::cmp::Reverse(d.severity()),
            d.code().as_bytes().to_vec(),
        )
    };
    assert!(found.windows(2).all(|pair| key(&pair[0]) <= key(&pair[1])));
    // N-2.5.
    let count = |severity| found.iter().filter(|d| d.severity() == severity).count();
    assert_eq!(summary.errors(), count(Severity::Error));
    assert_eq!(summary.warnings(), count(Severity::Warning));
    assert_eq!(summary.infos(), count(Severity::Info));
    assert_eq!(summary.is_clean(), summary.errors() == 0);
    // N-2.4: a selection of the codes, by the bits of the selection byte.
    let chosen: Vec<&str> = codes
        .iter()
        .enumerate()
        .filter(|(i, _)| selection >> (i % 8) & 1 == 1)
        .map(|(_, code)| *code)
        .collect();
    let only = Lint::new().only(chosen.iter().copied()).run(&program);
    let expected: Vec<_> = found
        .iter()
        .filter(|d| chosen.contains(&d.code()))
        .collect();
    assert!(only.diagnostics().iter().eq(expected));
});
