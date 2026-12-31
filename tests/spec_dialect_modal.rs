//! Modal data of dialects (state specification, section 1).

use nclex::dialect::{Code, Dialect, DialectErrorKind, WordRole};
use nclex::modal::{
    Compensation, Distance, Effect, FeedMode, LengthCompensation, Motion, Plane, SpeedMode,
    Spindle, Units,
};

/// The code `code` as a decimal.
fn n(code: u16) -> nclex::number::Decimal {
    nclex::number::Decimal::new(i64::from(code), 0).unwrap()
}

/// A code with one effect.
fn one(effect: Effect) -> Code {
    Code::new().with_effect(effect).unwrap()
}

/// Every effect of every code, as `(address, code, effect)`; the codes with
/// effects are whole numbers in these dialects.
fn all_effects(dialect: &Dialect) -> Vec<(char, u16, Effect)> {
    dialect
        .codes()
        .filter(|(_, _, entry)| !entry.effects().is_empty())
        .flat_map(|(address, code, entry)| {
            let code = u16::try_from(code.to_i64().unwrap()).unwrap();
            entry
                .effects()
                .iter()
                .map(move |effect| (address, code, effect))
        })
        .collect()
}

/// The single effect of a code, if it has one.
fn effect(dialect: &Dialect, address: char, code: u16) -> Option<Effect> {
    let effects = dialect.effects(address, code);
    assert!(effects.len() <= 1);
    effects.iter().next()
}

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
        (43, E::LengthCompensation(LengthCompensation::Positive)),
        (44, E::LengthCompensation(LengthCompensation::Negative)),
        (49, E::LengthCompensation(LengthCompensation::Off)),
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
        (2, E::ProgramEnd),
        (3, E::Spindle(Spindle::Clockwise)),
        (4, E::Spindle(Spindle::CounterClockwise)),
        (5, E::Spindle(Spindle::Stopped)),
        (6, E::ToolChange),
        (7, E::Coolant(true)),
        (8, E::Coolant(true)),
        (9, E::Coolant(false)),
        (19, E::Spindle(Spindle::Stopped)),
        (30, E::Spindle(Spindle::Stopped)),
        (30, E::ProgramEnd),
    ];
    g.into_iter()
        .map(|(code, effect)| ('G', code, effect))
        .chain(m.into_iter().map(|(code, effect)| ('M', code, effect)))
        .collect()
}

/// The effects of the axis-words group in the built-in dialect `name`, but
/// `reference-return` of `G28` and `G30` and the cycles of `fanuc-turn`.
fn axis_word_effects(name: &str) -> Vec<(u16, Effect)> {
    let no_move = Effect::NoMove;
    match name {
        "fanuc-mill" => vec![
            (4, no_move),
            (10, no_move),
            (51, no_move),
            (52, no_move),
            (65, Effect::Call),
            (66, Effect::Call),
            (68, no_move),
            (92, Effect::SetPosition),
        ],
        "haas-mill" => vec![
            (4, no_move),
            (10, no_move),
            (31, Effect::ReferenceReturn),
            (47, Effect::Call),
            (51, no_move),
            (52, no_move),
            (65, Effect::Call),
            (68, no_move),
            (92, Effect::SetPosition),
        ],
        "fanuc-turn" => vec![
            (4, no_move),
            (10, no_move),
            (50, Effect::SetPosition),
            (52, no_move),
            (65, Effect::Call),
            (70, no_move),
            (71, Effect::Call),
            (72, Effect::Call),
            (73, Effect::Call),
            (74, Effect::Call),
            (75, Effect::Call),
            (76, Effect::Call),
        ],
        _ => vec![],
    }
}

/// The table of M-1.1 as the built-in dialect `dialect` holds it: length
/// compensation only for the codes it knows, and no tool change in
/// `fanuc-turn`; `generic-iso` follows its sources from its revision 5: no
/// `G73`, `G74`, `G76`, and `M2`, `M30` also switch the coolant off, `M6`
/// also stops the spindle. The `M` codes of `haas-mill` follow Haas's manual
/// from its revision 5: `M2` only ends the program, `M6` and `M16` also stop
/// the spindle and switch the coolant off, `M30` also switches the coolant
/// off, `M89` stops the spindle and `M199` ends the program. From revision
/// 5, `G4`, `G10` and `G52` of `fanuc-mill` and `haas-mill` are `no-move`,
/// their `G65` is `call` and their `G92` is `set-position`; from revision 6,
/// their `G51` and `G68` are `no-move`, `G66` of `fanuc-mill` is `call`, and
/// `G31` and `G47` of `haas-mill` are `reference-return` and `call`.
/// `fanuc-turn` follows FANUC's G code system A from its revision 5: `G90`,
/// `G92` and `G94` are cycles whose axis words are not a move, `G98` and
/// `G99` set the feed mode, there is no `G86`, `G91` or `G95`, `G73`, `G74`
/// and `G76` are not drilling cycles, and its codes of the axis-words group
/// are those of `fanuc-mill` with `G50` for `G92` and the multiple repetitive
/// cycles `G70` to `G76`.
fn built_in_effects(dialect: &Dialect) -> Vec<(char, u16, Effect)> {
    let sourced = dialect.name() == "generic-iso";
    let haas = dialect.name() == "haas-mill";
    let lathe = dialect.name() == "fanuc-turn";
    let mut effects = Vec::new();
    for (address, code, effect) in specified_effects() {
        match effect {
            Effect::Motion(Motion::Cycle(73 | 74 | 76 | 86))
            | Effect::Distance(_)
            | Effect::FeedMode(_)
                if lathe =>
            {
                continue;
            }
            Effect::LengthCompensation(_) if dialect.code(address, n(code)).is_none() => continue,
            Effect::ToolChange if dialect.name() == "fanuc-turn" => continue,
            Effect::Spindle(Spindle::Stopped) if haas && (address, code) == ('M', 2) => continue,
            Effect::ProgramEnd if haas && code == 30 => {
                effects.push((address, code, Effect::Coolant(false)));
            }
            Effect::ToolChange if haas => {
                effects.push((address, code, Effect::Spindle(Spindle::Stopped)));
                effects.push((address, code, Effect::Coolant(false)));
            }
            Effect::Motion(Motion::Cycle(73 | 74 | 76)) if sourced => continue,
            Effect::ProgramEnd if sourced => effects.push((address, code, Effect::Coolant(false))),
            Effect::ToolChange if sourced => {
                effects.push((address, code, Effect::Spindle(Spindle::Stopped)));
            }
            _ => {}
        }
        effects.push((address, code, effect));
    }
    if haas {
        effects.extend([
            ('M', 16, Effect::Spindle(Spindle::Stopped)),
            ('M', 16, Effect::Coolant(false)),
            ('M', 16, Effect::ToolChange),
            ('M', 89, Effect::Spindle(Spindle::Stopped)),
            ('M', 199, Effect::ProgramEnd),
        ]);
    }
    // The speed group comes before the axis-words group (D-1.4).
    let (surface, rpm) = (
        Effect::SpeedMode(SpeedMode::Surface),
        Effect::SpeedMode(SpeedMode::Rpm),
    );
    let speed: &[(u16, Effect)] = match dialect.name() {
        "fanuc-mill" => &[(92, Effect::SpeedLimit), (96, surface), (97, rpm)],
        "fanuc-turn" => &[(50, Effect::SpeedLimit), (96, surface), (97, rpm)],
        "generic-iso" => &[(96, surface), (97, rpm)],
        _ => &[],
    };
    effects.extend(speed.iter().map(|&(code, effect)| ('G', code, effect)));
    let axis_words = axis_word_effects(dialect.name());
    effects.extend(axis_words.iter().map(|&(code, effect)| ('G', code, effect)));
    if lathe {
        for code in [90, 92, 94] {
            effects.push(('G', code, Effect::Motion(Motion::Cycle(code))));
            effects.push(('G', code, Effect::NoMove));
        }
        effects.push(('G', 98, Effect::FeedMode(FeedMode::PerMinute)));
        effects.push(('G', 99, Effect::FeedMode(FeedMode::PerRevolution)));
    }
    // A stable sort: each code keeps its effects in their order.
    effects.sort_by_key(|&(address, code, _)| (address, code));
    effects
}

#[test]
fn built_in_dialects_map_the_specified_codes() {
    for dialect in built_in() {
        let expected = built_in_effects(&dialect);
        assert_eq!(all_effects(&dialect), expected, "{}", dialect.name());
        for &(address, code, effect) in &expected {
            assert!(dialect.effects(address, code).contains(effect));
            assert!(
                dialect
                    .effects(address.to_ascii_lowercase(), code)
                    .contains(effect)
            );
        }
    }
    let lengths = |name| {
        let dialect = Dialect::built_in(name).unwrap();
        [43, 44, 49].map(|code| !dialect.effects('G', code).is_empty())
    };
    assert_eq!(lengths("fanuc-mill"), [true; 3]);
    assert_eq!(lengths("haas-mill"), [true; 3]);
    assert_eq!(lengths("generic-iso"), [true, false, true]);
    assert_eq!(lengths("fanuc-turn"), [false; 3]);
    assert_eq!(lengths("siemens-iso"), [false; 3]);
}

#[test]
fn other_codes_and_addresses_have_no_effect() {
    let dialect = Dialect::fanuc_mill();
    assert_eq!(effect(&dialect, 'G', 54), None);
    assert_eq!(effect(&dialect, 'M', 1), None);
    assert_eq!(effect(&dialect, 'X', 1), None);
    assert_eq!(effect(&dialect, 'é', 1), None);
}

#[test]
fn codes_can_be_mapped_remapped_and_unmapped() {
    let dialect = Dialect::new("shop")
        .unwrap()
        .with_code('g', n(117), one(Effect::Plane(Plane::XY)))
        .unwrap()
        .with_code('G', n(0), one(Effect::Motion(Motion::Linear)))
        .unwrap()
        .without_code('M', n(8))
        .unwrap();
    assert!(dialect.clone().without_code('M', n(999)).is_err());
    assert_eq!(effect(&dialect, 'G', 117), Some(Effect::Plane(Plane::XY)));
    assert_eq!(
        effect(&dialect, 'G', 0),
        Some(Effect::Motion(Motion::Linear))
    );
    assert_eq!(effect(&dialect, 'M', 8), None);
    assert_eq!(effect(&dialect, 'M', 7), Some(Effect::Coolant(true)));
    let effects = all_effects(&dialect);
    assert!(effects.is_sorted_by_key(|&(address, code, _)| (address, code)));
    let base = Dialect::new("base").unwrap();
    assert_eq!(effects.len(), all_effects(&base).len());
}

#[test]
fn only_g_and_m_codes_have_effects() {
    for address in ['T', 'x', '1', 'é'] {
        let error = Dialect::new("shop")
            .unwrap()
            .with_code(address, n(1), Code::new())
            .unwrap_err();
        assert_eq!(error.kind(), DialectErrorKind::InvalidCodeAddress(address));
    }
}

#[test]
fn built_in_dialects_have_the_specified_word_addresses() {
    for dialect in built_in() {
        let addresses: String = WordRole::ALL
            .iter()
            .map(|&role| dialect.address(role).unwrap_or('-'))
            .collect();
        // A Fanuc lathe's `T` word gives the offset number (D-5.1).
        let expected = if dialect.name() == "fanuc-turn" {
            "T--FS"
        } else {
            "TDHFS"
        };
        assert_eq!(addresses, expected, "{}", dialect.name());
        assert!(!dialect.absolute_arc_centres());
    }
}

#[test]
fn word_addresses_are_letters_kept_in_upper_case() {
    let dialect = Dialect::new("shop")
        .unwrap()
        .with_address(WordRole::Tool, 'q')
        .unwrap()
        .with_address(WordRole::Speed, 'P')
        .unwrap();
    assert_eq!(dialect.address(WordRole::Tool), Some('Q'));
    assert_eq!(dialect.address(WordRole::Speed), Some('P'));
    assert_eq!(dialect.address(WordRole::Feed), Some('F'));
    for bad in ['1', '#', 'é'] {
        let error = Dialect::new("shop")
            .unwrap()
            .with_address(WordRole::Feed, bad)
            .unwrap_err();
        assert_eq!(error.kind(), DialectErrorKind::InvalidAddress(bad));
    }
}

#[test]
fn a_word_role_may_have_no_address() {
    let lathe = Dialect::new("lathe")
        .unwrap()
        .with_address(WordRole::LengthOffset, None)
        .unwrap();
    assert_eq!(lathe.address(WordRole::LengthOffset), None);
    assert_eq!(lathe.address(WordRole::RadiusOffset), Some('D'));
    // The letter it had is free for another role (D-2.1).
    let lathe = lathe.with_address(WordRole::RadiusOffset, 'h').unwrap();
    assert_eq!(lathe.address(WordRole::RadiusOffset), Some('H'));
    // And an address can be given back.
    let back = lathe.with_address(WordRole::LengthOffset, 'q').unwrap();
    assert_eq!(back.address(WordRole::LengthOffset), Some('Q'));
}

#[test]
fn arc_centres_can_be_absolute() {
    let dialect = Dialect::new("shop")
        .unwrap()
        .with_absolute_arc_centres(true);
    assert!(dialect.absolute_arc_centres());
    assert_ne!(dialect, Dialect::new("shop").unwrap());
}

#[test]
fn m_1_5_built_in_dialects_have_an_arc_tolerance_of_0_002_mm_and_0_0002_in() {
    let mm: nclex::number::Decimal = "0.002".parse().unwrap();
    let inch: nclex::number::Decimal = "0.0002".parse().unwrap();
    for dialect in built_in().chain([Dialect::new("shop").unwrap()]) {
        assert_eq!(
            dialect.arc_tolerance(Units::Millimetre),
            mm,
            "{}",
            dialect.name()
        );
        assert_eq!(
            dialect.arc_tolerance(Units::Inch),
            inch,
            "{}",
            dialect.name()
        );
    }
}

#[test]
fn m_1_5_the_arc_tolerance_can_be_set_and_is_never_negative() {
    let zero = "0".parse().unwrap();
    let dialect = Dialect::new("shop")
        .unwrap()
        .with_arc_tolerance(Units::Inch, zero)
        .unwrap();
    assert_eq!(dialect.arc_tolerance(Units::Inch), zero);
    // The other unit system keeps its own.
    assert_eq!(
        dialect.arc_tolerance(Units::Millimetre),
        Dialect::new("shop")
            .unwrap()
            .arc_tolerance(Units::Millimetre)
    );
    assert_ne!(dialect, Dialect::new("shop").unwrap());
    let negative = "-0.001".parse().unwrap();
    let error = Dialect::new("shop")
        .unwrap()
        .with_arc_tolerance(Units::Millimetre, negative)
        .unwrap_err();
    assert_eq!(
        error.kind(),
        DialectErrorKind::InvalidArcTolerance(negative)
    );
    assert!(error.to_string().contains("arc tolerance"), "{error}");
}

#[test]
fn modal_data_is_part_of_equality() {
    let base = Dialect::new("shop").unwrap();
    let changed = base.clone().without_code('G', n(17)).unwrap();
    assert_ne!(changed, base);
    let restored = changed
        .with_code('G', n(17), one(Effect::Plane(Plane::XY)))
        .unwrap();
    assert_eq!(restored, base);
}
