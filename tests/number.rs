//! Fixed-point decimal values (lexical specification, section 5).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use nclex::number::{Decimal, DecimalErrorKind};

fn d(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn parts(text: &str) -> (i64, u8) {
    let value = d(text);
    (value.mantissa(), value.scale())
}

fn hash(value: Decimal) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn l_5_1_parses_every_written_form() {
    assert_eq!(parts("10.5"), (105, 1));
    assert_eq!(parts("010.500"), (10500, 3));
    assert_eq!(parts("+.5"), (5, 1));
    assert_eq!(parts("-1.5"), (-15, 1));
    assert_eq!(parts("2."), (2, 0));
    assert_eq!(parts(".5"), (5, 1));
    assert_eq!(parts("0"), (0, 0));
    assert_eq!(parts("-0"), (0, 0));
    assert_eq!(parts("300"), (300, 0));
}

#[test]
fn rejects_text_that_is_not_a_number() {
    for text in [
        "", "+", "-", ".", "+.", "1.2.3", " 1", "1 ", "1e5", "x", "--1", "\u{0661}",
    ] {
        let error = text.parse::<Decimal>().unwrap_err();
        assert_eq!(error.kind(), DecimalErrorKind::Invalid, "{text:?}");
    }
}

#[test]
fn l_5_2_eighteen_significant_digits_fit() {
    assert_eq!(parts("999999999999999999"), (999_999_999_999_999_999, 0));
    assert_eq!(parts("-999999999999999999"), (-999_999_999_999_999_999, 0));
    assert_eq!(parts("0000000000000000000001"), (1, 0));
    assert_eq!(parts("0.000000000000000001"), (1, 18));
    assert_eq!(parts("1.00000000000000000"), (100_000_000_000_000_000, 17));
}

#[test]
fn l_5_2_more_digits_are_out_of_range() {
    for text in [
        "1000000000000000000",
        "-1000000000000000000",
        "0.0000000000000000001",
        "1.000000000000000000",
        "99999999999999999999999999",
    ] {
        let error = text.parse::<Decimal>().unwrap_err();
        assert_eq!(error.kind(), DecimalErrorKind::OutOfRange, "{text:?}");
    }
}

#[test]
fn displays_canonical_digits_with_the_written_scale() {
    assert_eq!(d("010.500").to_string(), "10.500");
    assert_eq!(d("-.5").to_string(), "-0.5");
    assert_eq!(d("2.").to_string(), "2");
    assert_eq!(d(".05").to_string(), "0.05");
    assert_eq!(d("-1.5").to_string(), "-1.5");
    assert_eq!(
        d("-0.000000000000000001").to_string(),
        "-0.000000000000000001"
    );
    assert_eq!(d("-999999999999999999").to_string(), "-999999999999999999");
}

#[test]
fn compares_by_numeric_value() {
    assert_eq!(d("10.5"), d("10.50"));
    assert_eq!(d("010.500"), d("+10.5"));
    assert_eq!(d("0"), d("-0.000"));
    assert_ne!(d("10.5"), d("10.51"));
    assert!(d("-1") < d("0.5"));
    assert!(d("1.10") > d("1.09"));
    assert!(d("999999999999999999") > d("0.999999999999999999"));
    assert!(d("-999999999999999999") < d("-0.000000000000000001"));
}

#[test]
fn equal_values_hash_equally() {
    assert_eq!(hash(d("10.5")), hash(d("10.500")));
    assert_eq!(hash(d("2")), hash(d("2.")));
    assert_eq!(hash(d("0")), hash(d("0.0")));
}

#[test]
fn constructs_from_parts() {
    assert_eq!(Decimal::new(105, 1), Some(d("10.5")));
    assert_eq!(
        Decimal::new(-5, 18).map(|v| v.to_string()).as_deref(),
        Some("-0.000000000000000005")
    );
    assert_eq!(Decimal::new(1, 19), None);
    assert_eq!(Decimal::new(1_000_000_000_000_000_000, 0), None);
    assert_eq!(Decimal::new(-1_000_000_000_000_000_000, 0), None);
    assert_eq!(Decimal::new(i64::MIN, 0), None);
}

#[test]
fn converts_to_integers_and_floats() {
    assert_eq!(d("2.").to_i64(), Some(2));
    assert_eq!(d("2.000").to_i64(), Some(2));
    assert_eq!(d("-3").to_i64(), Some(-3));
    assert_eq!(d("1.5").to_i64(), None);
    assert!(d("2.0").is_integer());
    assert!(!d("0.1").is_integer());
    assert!((d("10.5").to_f64() - 10.5).abs() < f64::EPSILON);
    assert!((d("-.25").to_f64() + 0.25).abs() < f64::EPSILON);
}

#[test]
fn checked_add_is_exact_and_keeps_the_larger_scale() {
    let sum = |a: &str, b: &str| d(a).checked_add(d(b)).map(|v| v.to_string());
    assert_eq!(sum("1.5", "0.25").as_deref(), Some("1.75"));
    assert_eq!(sum("1.50", "-1.5").as_deref(), Some("0.00"));
    assert_eq!(sum("-2", "0.001").as_deref(), Some("-1.999"));
    assert_eq!(
        sum("999999999999999999", "0").as_deref(),
        Some("999999999999999999")
    );
    assert_eq!(sum("999999999999999999", "1"), None);
    assert_eq!(sum("99999999999999999.9", "0.01"), None);
    assert_eq!(sum("-999999999999999999", "-1"), None);
}
