//! Modal data of dialects (state specification, section 1).

use nclex::dialect::{Dialect, DialectErrorKind, WordRole};
use nclex::modal::{Compensation, Distance, Effect, FeedMode, Motion, Plane, Spindle, Units};

fn built_in() -> impl Iterator<Item = Dialect> {
    Dialect::BUILT_IN
        .iter()
        .filter_map(|name| Dialect::built_in(name))
}

/// The table of M-1.1.
fn specified_effects() -> Vec<(char, u16, Effect)> {
    use Effect as E;
    let mut g = vec![
        (0, E::Motion(Motion::Rapid)),
        (1, E::Motion(Motion::Linear)),
        (2, E::Motion(Motion::ArcClockwise)),
        (3, E::Motion(Motion::ArcCounterClockwise)),
        (17, E::Plane(Plane::XY)),
        (18, E::Plane(Plane::ZX)),
        (19, E::Plane(Plane::YZ)),
        (20, E::Units(Units::Inch)),
        (21, E::Units(Units::Millimetre)),
        (28, E::ReferenceReturn),
        (30, E::ReferenceReturn),
        (40, E::Compensation(Compensation::Off)),
        (41, E::Compensation(Compensation::Left)),
        (42, E::Compensation(Compensation::Right)),
        (53, E::ReferenceReturn),
        (73, E::Motion(Motion::Cycle(73))),
        (74, E::Motion(Motion::Cycle(74))),
        (76, E::Motion(Motion::Cycle(76))),
        (80, E::CancelCycle),
    ];
    g.extend((81..=89).map(|code| (code, E::Motion(Motion::Cycle(code)))));
    g.extend([
        (90, E::Distance(Distance::Absolute)),
        (91, E::Distance(Distance::Incremental)),
        (94, E::FeedMode(FeedMode::PerMinute)),
        (95, E::FeedMode(FeedMode::PerRevolution)),
    ]);
    let m = [
        (2, E::Spindle(Spindle::Stopped)),
        (3, E::Spindle(Spindle::Clockwise)),
        (4, E::Spindle(Spindle::CounterClockwise)),
        (5, E::Spindle(Spindle::Stopped)),
        (7, E::Coolant(true)),
        (8, E::Coolant(true)),
        (9, E::Coolant(false)),
        (19, E::Spindle(Spindle::Stopped)),
        (30, E::Spindle(Spindle::Stopped)),
    ];
    g.into_iter()
        .map(|(code, effect)| ('G', code, effect))
        .chain(m.into_iter().map(|(code, effect)| ('M', code, effect)))
        .collect()
}

#[test]
fn built_in_dialects_map_the_specified_codes() {
    let expected = specified_effects();
    for dialect in built_in() {
        assert_eq!(
            dialect.effects().collect::<Vec<_>>(),
            expected,
            "{}",
            dialect.name()
        );
        for &(address, code, effect) in &expected {
            assert_eq!(dialect.effect(address, code), Some(effect));
            assert_eq!(
                dialect.effect(address.to_ascii_lowercase(), code),
                Some(effect)
            );
        }
    }
}

#[test]
fn other_codes_and_addresses_have_no_effect() {
    let dialect = Dialect::fanuc_mill();
    assert_eq!(dialect.effect('G', 54), None);
    assert_eq!(dialect.effect('M', 6), None);
    assert_eq!(dialect.effect('X', 1), None);
    assert_eq!(dialect.effect('é', 1), None);
}

#[test]
fn codes_can_be_mapped_remapped_and_unmapped() {
    let dialect = Dialect::new("shop")
        .with_effect('g', 117, Some(Effect::Plane(Plane::XY)))
        .unwrap()
        .with_effect('G', 0, Some(Effect::Motion(Motion::Linear)))
        .unwrap()
        .with_effect('M', 8, None)
        .unwrap()
        .with_effect('M', 999, None)
        .unwrap();
    assert_eq!(dialect.effect('G', 117), Some(Effect::Plane(Plane::XY)));
    assert_eq!(dialect.effect('G', 0), Some(Effect::Motion(Motion::Linear)));
    assert_eq!(dialect.effect('M', 8), None);
    assert_eq!(dialect.effect('M', 7), Some(Effect::Coolant(true)));
    let effects: Vec<_> = dialect.effects().collect();
    assert!(effects.is_sorted_by_key(|&(address, code, _)| (address, code)));
    assert_eq!(effects.len(), specified_effects().len());
}

#[test]
fn only_g_and_m_codes_have_effects() {
    for address in ['T', 'x', '1', 'é'] {
        let error = Dialect::new("shop")
            .with_effect(address, 1, None)
            .unwrap_err();
        assert_eq!(error.kind(), DialectErrorKind::InvalidCodeAddress(address));
    }
}

#[test]
fn built_in_dialects_have_the_specified_word_addresses() {
    for dialect in built_in() {
        let addresses: String = WordRole::ALL
            .iter()
            .map(|&role| dialect.address(role))
            .collect();
        assert_eq!(addresses, "TDHFS", "{}", dialect.name());
        assert!(!dialect.absolute_arc_centres());
    }
}

#[test]
fn word_addresses_are_letters_kept_in_upper_case() {
    let dialect = Dialect::new("shop")
        .with_address(WordRole::Tool, 'q')
        .unwrap()
        .with_address(WordRole::Speed, 'R')
        .unwrap();
    assert_eq!(dialect.address(WordRole::Tool), 'Q');
    assert_eq!(dialect.address(WordRole::Speed), 'R');
    assert_eq!(dialect.address(WordRole::Feed), 'F');
    for bad in ['1', '#', 'é'] {
        let error = Dialect::new("shop")
            .with_address(WordRole::Feed, bad)
            .unwrap_err();
        assert_eq!(error.kind(), DialectErrorKind::InvalidAddress(bad));
    }
}

#[test]
fn arc_centres_can_be_absolute() {
    let dialect = Dialect::new("shop").with_absolute_arc_centres(true);
    assert!(dialect.absolute_arc_centres());
    assert_ne!(dialect, Dialect::new("shop"));
}

#[test]
fn m_1_5_built_in_dialects_have_an_arc_tolerance_of_0_002() {
    let expected: nclex::number::Decimal = "0.002".parse().unwrap();
    for dialect in built_in().chain([Dialect::new("shop")]) {
        assert_eq!(dialect.arc_tolerance(), expected, "{}", dialect.name());
    }
}

#[test]
fn m_1_5_the_arc_tolerance_can_be_set_and_is_never_negative() {
    let zero = "0".parse().unwrap();
    let dialect = Dialect::new("shop").with_arc_tolerance(zero).unwrap();
    assert_eq!(dialect.arc_tolerance(), zero);
    assert_ne!(dialect, Dialect::new("shop"));
    let negative = "-0.001".parse().unwrap();
    let error = Dialect::new("shop")
        .with_arc_tolerance(negative)
        .unwrap_err();
    assert_eq!(
        error.kind(),
        DialectErrorKind::InvalidArcTolerance(negative)
    );
    assert!(error.to_string().contains("arc tolerance"), "{error}");
}

#[test]
fn modal_data_is_part_of_equality() {
    let base = Dialect::new("shop");
    let changed = base.clone().with_effect('G', 17, None).unwrap();
    assert_ne!(changed, base);
    let restored = changed
        .with_effect('G', 17, Some(Effect::Plane(Plane::XY)))
        .unwrap();
    assert_eq!(restored, base);
}
