//! The dialect value (dialect specification, sections 1 and 2): names, the
//! code tables with their effects and descriptions, complete tables, radius
//! tolerance, and the consistency rules every builder keeps.

use nclex::dialect::{Code, Dialect, DialectErrorKind, WordRole};
use nclex::modal::{Effect, FeedMode, LengthCompensation, Motion, Plane, Spindle, Units};
use nclex::number::Decimal;

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn shop() -> Dialect {
    Dialect::new("shop").unwrap()
}

fn kind<T: std::fmt::Debug>(result: Result<T, nclex::dialect::DialectError>) -> DialectErrorKind {
    result.unwrap_err().kind()
}

fn built_in() -> impl Iterator<Item = Dialect> {
    Dialect::BUILT_IN
        .iter()
        .filter_map(|name| Dialect::built_in(name))
}

// D-1.2 Name.

#[test]
fn a_name_is_lower_case_letters_digits_and_hyphens_starting_with_a_letter() {
    for name in ["shop", "a", "shop-vmc-2", &"x".repeat(64)] {
        assert_eq!(Dialect::new(name.to_owned()).unwrap().name(), name);
    }
    for name in [
        "",
        "Shop",
        "1shop",
        "-shop",
        "shop_mill",
        "shop vmc",
        "shöp",
        &"x".repeat(65),
    ] {
        assert_eq!(
            kind(Dialect::new(name.to_owned())),
            DialectErrorKind::InvalidName,
            "{name:?}"
        );
    }
}

#[test]
fn a_built_in_name_is_not_a_user_dialect_name() {
    for name in Dialect::BUILT_IN {
        assert_eq!(kind(Dialect::new(name)), DialectErrorKind::ReservedName);
    }
}

// D-1.3 Codes.

#[test]
fn a_code_is_a_decimal_value() {
    let fanuc = Dialect::fanuc_mill();
    for written in ["1", "01", "1.0", "001.000"] {
        let effects = fanuc.code('G', dec(written)).map(Code::effects);
        assert_eq!(
            effects.map(|e| e.iter().collect::<Vec<_>>()),
            Some(vec![Effect::Motion(Motion::Linear)]),
            "{written}"
        );
    }
    // The address in either case.
    assert!(fanuc.code('g', dec("1")).is_some());
    assert!(fanuc.code('M', dec("3")).is_some());
    // G54.1 is another code than G54.
    let shop = shop().with_code('G', dec("54.1"), Code::new()).unwrap();
    assert!(shop.code('G', dec("54.1")).is_some());
    assert!(shop.code('G', dec("54.10")).is_some());
    assert!(shop.code('G', dec("54.2")).is_none());
}

#[test]
fn a_code_has_effects_and_an_optional_description() {
    let end = Code::new()
        .with_effect(Effect::Spindle(Spindle::Stopped))
        .unwrap()
        .with_effect(Effect::Coolant(false))
        .unwrap()
        .with_description("End of program")
        .unwrap();
    let shop = shop().with_code('M', dec("30"), end.clone()).unwrap();
    let code = shop.code('M', dec("30")).unwrap();
    assert_eq!(code, &end);
    assert_eq!(code.description(), Some("End of program"));
    assert_eq!(
        code.effects().iter().collect::<Vec<_>>(),
        [Effect::Spindle(Spindle::Stopped), Effect::Coolant(false)]
    );
    assert_eq!(Code::new().description(), None);
    assert!(Code::new().effects().is_empty());
}

#[test]
fn effects_of_a_code_by_integer_value() {
    let fanuc = Dialect::fanuc_mill();
    assert_eq!(
        fanuc.effects('m', 3).iter().collect::<Vec<_>>(),
        [Effect::Spindle(Spindle::Clockwise)]
    );
    // An unknown code, and a code of another address, have none.
    assert!(fanuc.effects('G', 999).is_empty());
    assert!(fanuc.effects('T', 1).is_empty());
}

#[test]
fn a_known_code_without_effects_changes_no_state() {
    let shop = shop()
        .with_code(
            'G',
            dec("4"),
            Code::new().with_description("Dwell").unwrap(),
        )
        .unwrap();
    assert!(shop.code('G', dec("4")).is_some());
    assert!(shop.effects('G', 4).is_empty());
}

#[test]
fn with_code_replaces_the_whole_entry() {
    let rapid = Code::new()
        .with_effect(Effect::Motion(Motion::Rapid))
        .unwrap();
    let shop = shop()
        .with_code(
            'G',
            dec("0"),
            Code::new().with_description("Rapid").unwrap(),
        )
        .unwrap()
        .with_code('G', dec("00"), rapid.clone())
        .unwrap();
    assert_eq!(shop.code('G', dec("0")), Some(&rapid));
}

#[test]
fn without_code_removes_a_known_code() {
    let shop = shop().without_code('G', dec("1")).unwrap();
    assert!(shop.code('G', dec("1")).is_none());
    assert!(shop.effects('G', 1).is_empty());
    assert_eq!(
        kind(shop.without_code('G', dec("1"))),
        DialectErrorKind::UnknownCode('G', dec("1"))
    );
}

#[test]
fn codes_are_listed_by_address_then_value_in_shortest_form() {
    let shop = shop()
        .with_code('G', dec("54.10"), Code::new())
        .unwrap()
        .with_code('G', dec("054"), Code::new())
        .unwrap();
    let listed: Vec<_> = shop
        .codes()
        .map(|(address, code, _)| format!("{address}{code}"))
        .collect();
    let at = |code: &str| listed.iter().position(|c| c == code).unwrap();
    assert!(at("G53") < at("G54") && at("G54") < at("G54.1") && at("G54.1") < at("G80"));
    assert!(listed.iter().take_while(|c| c.starts_with('G')).count() < listed.len());
    assert!(
        listed
            .iter()
            .skip_while(|c| c.starts_with('G'))
            .all(|c| c.starts_with('M'))
    );
    assert!(listed.contains(&"G54.1".to_owned()));
}

#[test]
fn only_g_and_m_have_code_tables() {
    for address in ['T', 'x', '1'] {
        assert_eq!(
            kind(shop().with_code(address, dec("1"), Code::new())),
            DialectErrorKind::InvalidCodeAddress(address)
        );
        assert_eq!(
            kind(shop().with_complete_table(address, true)),
            DialectErrorKind::InvalidCodeAddress(address)
        );
    }
}

#[test]
fn a_code_is_not_negative() {
    assert_eq!(
        kind(shop().with_code('G', dec("-1"), Code::new())),
        DialectErrorKind::InvalidCode('G', dec("-1"))
    );
}

#[test]
fn only_an_integer_code_up_to_65535_is_a_cycle() {
    let one = |motion| Code::new().with_effect(Effect::Motion(motion)).unwrap();
    let cycle = one(Motion::Cycle(65535));
    for code in ["54.1", "65536"] {
        assert_eq!(
            kind(shop().with_code('G', dec(code), cycle.clone())),
            DialectErrorKind::EffectOnCode('G', dec(code)),
            "{code}"
        );
        // The code may have any other effect, or none.
        assert!(shop().with_code('G', dec(code), one(Motion::Rapid)).is_ok());
        assert!(shop().with_code('G', dec(code), Code::new()).is_ok());
    }
    assert!(shop().with_code('G', dec("65535"), cycle).is_ok());
}

#[test]
fn a_description_is_one_line_of_1_to_80_characters() {
    assert!(Code::new().with_description("Ø".repeat(80)).is_ok());
    for text in [
        String::new(),
        "x".repeat(81),
        "tab\there".into(),
        "two\nlines".into(),
    ] {
        assert_eq!(
            kind(Code::new().with_description(text.clone())),
            DialectErrorKind::InvalidDescription,
            "{text:?}"
        );
    }
}

#[test]
fn complete_tables_are_chosen_per_address() {
    let shop = shop()
        .with_complete_table('G', false)
        .and_then(|d| d.with_complete_table('M', false))
        .and_then(|d| d.with_complete_table('g', true))
        .unwrap();
    assert!(shop.has_complete_table('G'));
    assert!(!shop.has_complete_table('M'));
    assert!(!shop.has_complete_table('T'));
    let shop = shop.with_complete_table('G', false).unwrap();
    assert!(!shop.has_complete_table('G'));
}

// D-1.4 Effects.

#[test]
fn a_code_has_at_most_one_effect_of_each_group() {
    let stop = Code::new()
        .with_effect(Effect::Spindle(Spindle::Stopped))
        .unwrap();
    assert_eq!(
        kind(
            stop.clone()
                .with_effect(Effect::Spindle(Spindle::Clockwise))
        ),
        DialectErrorKind::ConflictingEffects(
            Effect::Spindle(Spindle::Stopped),
            Effect::Spindle(Spindle::Clockwise)
        )
    );
    assert_eq!(
        kind(stop.with_effect(Effect::Spindle(Spindle::Stopped))),
        DialectErrorKind::RepeatedEffect(Effect::Spindle(Spindle::Stopped))
    );
    // A cycle and its cancellation are one group, motion.
    let cycle = Code::new()
        .with_effect(Effect::Motion(Motion::Cycle(81)))
        .unwrap();
    assert!(matches!(
        kind(cycle.with_effect(Effect::CancelCycle)),
        DialectErrorKind::ConflictingEffects(..)
    ));
    // A reference return and the other effects on axis words are one group.
    let back = Code::new().with_effect(Effect::ReferenceReturn).unwrap();
    for other in [Effect::NoMove, Effect::Call, Effect::SetPosition] {
        assert_eq!(
            kind(back.clone().with_effect(other)),
            DialectErrorKind::ConflictingEffects(Effect::ReferenceReturn, other)
        );
    }
}

#[test]
fn effects_come_in_the_order_of_the_groups() {
    let code = Code::new()
        .with_effect(Effect::Coolant(false))
        .unwrap()
        .with_effect(Effect::Plane(Plane::XY))
        .unwrap()
        .with_effect(Effect::Motion(Motion::Linear))
        .unwrap();
    assert_eq!(
        code.effects().iter().collect::<Vec<_>>(),
        [
            Effect::Motion(Motion::Linear),
            Effect::Plane(Plane::XY),
            Effect::Coolant(false)
        ]
    );
    assert_eq!(code.effects().len(), 3);
    assert!(code.effects().contains(Effect::Plane(Plane::XY)));
    assert!(!code.effects().contains(Effect::Plane(Plane::ZX)));
}

// D-1.4 The effects 0.3 read by number: tool change, program end and length
// compensation; D-5.1 revision 2.

/// The codes of `dialect` that have `effect`, as `G43`, `M6`.
fn codes_of(dialect: &Dialect, effect: Effect) -> Vec<String> {
    dialect
        .codes()
        .filter(|(_, _, entry)| entry.effects().contains(effect))
        .map(|(address, code, _)| format!("{address}{code}"))
        .collect()
}

#[test]
fn tools_change_by_the_codes_that_have_the_effect_tool_change() {
    for dialect in built_in() {
        // Haas's `M16` is its `M6` (D-5.1, `haas-mill` revision 5).
        let expected: &[&str] = match dialect.name() {
            "fanuc-turn" => &[],
            "haas-mill" => &["M6", "M16"],
            _ => &["M6"],
        };
        assert_eq!(
            codes_of(&dialect, Effect::ToolChange),
            expected,
            "{}",
            dialect.name()
        );
    }
    // A turret of one's own: `M6` known, but no code changes tools.
    let turret = Dialect::fanuc_mill()
        .with_code('M', dec("6"), Code::new())
        .unwrap();
    assert_eq!(codes_of(&turret, Effect::ToolChange), Vec::<String>::new());
    // A tool change by `M106`, and none by `M6`.
    let changer = Code::new().with_effect(Effect::ToolChange).unwrap();
    let shop = turret.with_code('M', dec("106"), changer).unwrap();
    assert_eq!(codes_of(&shop, Effect::ToolChange), ["M106"]);
}

#[test]
fn programs_end_by_m2_and_m30_in_every_built_in_dialect() {
    for dialect in built_in() {
        // Haas's `M199` also ends a program (D-5.1, `haas-mill` revision 5).
        let expected: &[&str] = if dialect.name() == "haas-mill" {
            &["M2", "M30", "M199"]
        } else {
            &["M2", "M30"]
        };
        assert_eq!(
            codes_of(&dialect, Effect::ProgramEnd),
            expected,
            "{}",
            dialect.name()
        );
        let end = dialect.effects('M', 30);
        assert!(
            end.contains(Effect::Spindle(Spindle::Stopped)),
            "{}",
            dialect.name()
        );
        assert!(end.contains(Effect::ProgramEnd), "{}", dialect.name());
    }
}

#[test]
fn length_compensation_where_the_dialect_knows_its_codes() {
    let compensation = |dialect: &Dialect| -> Vec<(String, LengthCompensation)> {
        dialect
            .codes()
            .filter_map(|(address, code, entry)| {
                entry.effects().iter().find_map(|effect| match effect {
                    Effect::LengthCompensation(mode) => Some((format!("{address}{code}"), mode)),
                    _ => None,
                })
            })
            .collect()
    };
    let three = [
        ("G43".to_owned(), LengthCompensation::Positive),
        ("G44".to_owned(), LengthCompensation::Negative),
        ("G49".to_owned(), LengthCompensation::Off),
    ];
    assert_eq!(compensation(&Dialect::fanuc_mill()), three);
    assert_eq!(compensation(&Dialect::haas_mill()), three);
    assert_eq!(
        compensation(&Dialect::generic_iso()),
        [three[0].clone(), three[2].clone()]
    );
    for name in ["fanuc-turn", "siemens-iso"] {
        let dialect = Dialect::built_in(name).unwrap();
        assert_eq!(compensation(&dialect), [], "{name}");
    }
}

#[test]
fn the_new_effects_have_their_own_groups() {
    let code = Code::new()
        .with_effect(Effect::Spindle(Spindle::Stopped))
        .and_then(|c| c.with_effect(Effect::ProgramEnd))
        .and_then(|c| c.with_effect(Effect::ToolChange))
        .and_then(|c| c.with_effect(Effect::LengthCompensation(LengthCompensation::Off)))
        .unwrap();
    assert_eq!(code.effects().len(), 4);
    // A second effect of the length compensation group conflicts.
    let error = code
        .with_effect(Effect::LengthCompensation(LengthCompensation::Positive))
        .unwrap_err();
    assert!(matches!(
        error.kind(),
        DialectErrorKind::ConflictingEffects(..)
    ));
}

#[test]
fn radius_tolerance_is_a_decimal_of_at_least_0_for_each_unit_system() {
    for dialect in built_in().chain([shop()]) {
        assert_eq!(dialect.radius_tolerance(Units::Millimetre), dec("0.003"));
        assert_eq!(dialect.radius_tolerance(Units::Inch), dec("0.0003"));
    }
    let shop = shop()
        .with_radius_tolerance(Units::Millimetre, dec("0"))
        .unwrap();
    assert_eq!(shop.radius_tolerance(Units::Millimetre), dec("0"));
    assert_eq!(shop.radius_tolerance(Units::Inch), dec("0.0003"));
    assert_eq!(
        kind(shop.with_radius_tolerance(Units::Inch, dec("-0.001"))),
        DialectErrorKind::InvalidRadiusTolerance(dec("-0.001"))
    );
}

// D-2.1 One role per character.

#[test]
fn an_axis_takes_no_letter_with_another_role() {
    // Fixed meanings, the block address and the word addresses.
    for letter in [
        'G', 'M', 'O', 'I', 'J', 'K', 'R', 'N', 'T', 'D', 'H', 'F', 'S',
    ] {
        assert_eq!(
            kind(shop().with_axes(['X', letter])),
            DialectErrorKind::ConflictingRole(letter),
            "{letter}"
        );
    }
    assert_eq!(
        kind(shop().with_axes(['x', 'n'])),
        DialectErrorKind::ConflictingRole('N')
    );
}

#[test]
fn a_word_address_takes_no_letter_with_another_role() {
    // Another word's address, an axis, the block address, a fixed meaning.
    for letter in ['D', 'X', 'N', 'G', 'R'] {
        assert_eq!(
            kind(shop().with_address(WordRole::Tool, letter)),
            DialectErrorKind::ConflictingRole(letter),
            "{letter}"
        );
    }
    // Its own address again is no conflict.
    assert!(shop().with_address(WordRole::Tool, 't').is_ok());
}

#[test]
fn the_block_address_takes_no_letter_with_another_role() {
    for letter in ['X', 'T', 'G', 'O'] {
        assert_eq!(
            kind(shop().with_block_address(letter)),
            DialectErrorKind::ConflictingRole(letter),
            "{letter}"
        );
    }
    assert!(shop().with_block_address('n').is_ok());
}

#[test]
fn a_role_moves_through_a_free_letter() {
    // Swapping T and D takes three steps through a letter without a role.
    let swapped = shop()
        .with_address(WordRole::Tool, 'Q')
        .and_then(|d| d.with_address(WordRole::RadiusOffset, 'T'))
        .and_then(|d| d.with_address(WordRole::Tool, 'D'))
        .unwrap();
    assert_eq!(swapped.address(WordRole::Tool), Some('D'));
    assert_eq!(swapped.address(WordRole::RadiusOffset), Some('T'));
}

#[test]
fn a_role_without_an_address_frees_its_letter() {
    // A lathe whose H is the incremental address of C (D-1.7, M-1.2).
    let taken = shop().with_incremental_addresses([('C', 'H')]);
    assert_eq!(kind(taken), DialectErrorKind::ConflictingRole('H'));
    let lathe = shop()
        .with_address(WordRole::LengthOffset, None)
        .and_then(|d| d.with_incremental_addresses([('C', 'H')]))
        .unwrap();
    assert_eq!(lathe.incremental_axis('H'), Some('C'));
    // The letter is now taken from the role.
    assert_eq!(
        kind(lathe.with_address(WordRole::LengthOffset, 'H')),
        DialectErrorKind::ConflictingRole('H')
    );
}

#[test]
fn a_list_has_no_repeated_item() {
    assert_eq!(
        kind(shop().with_axes(['X', 'Y', 'x'])),
        DialectErrorKind::RepeatedItem('X')
    );
    assert_eq!(
        kind(shop().with_program_delimiters(['%', '$', '%'])),
        DialectErrorKind::RepeatedItem('%')
    );
}

#[test]
fn built_in_dialects_keep_the_consistency_rules() {
    for dialect in built_in() {
        let name = dialect.name().to_owned();
        let mut letters: Vec<char> = "GMOIJKR".chars().collect();
        letters.push(dialect.block_address());
        letters.extend(
            WordRole::ALL
                .iter()
                .filter_map(|&role| dialect.address(role)),
        );
        letters.extend(dialect.axes());
        for (axis, address) in dialect.incremental_addresses() {
            assert!(dialect.is_axis(axis), "{name}: {axis}");
            letters.push(address);
        }
        let count = letters.len();
        letters.sort_unstable();
        letters.dedup();
        assert_eq!(letters.len(), count, "{name}");
    }
}

// D-1.7 Incremental addresses, and D-2.1 for them.

#[test]
fn an_incremental_address_moves_one_axis() {
    let lathe = shop()
        .with_axes(['X', 'Z', 'C'])
        .and_then(|d| d.with_incremental_addresses([('x', 'u'), ('Z', 'W')]))
        .unwrap();
    assert_eq!(
        lathe.incremental_addresses().collect::<Vec<_>>(),
        [('X', 'U'), ('Z', 'W')]
    );
    assert_eq!(lathe.incremental_axis('u'), Some('X'));
    assert_eq!(lathe.incremental_axis('W'), Some('Z'));
    assert_eq!(lathe.incremental_axis('X'), None);
    assert_eq!(lathe.incremental_axis('é'), None);
    // An incremental address is not an axis.
    assert!(!lathe.is_axis('U'));
    // A new list replaces the old; an empty list gives none.
    let one = lathe
        .clone()
        .with_incremental_addresses([('C', 'V')])
        .unwrap();
    assert_eq!(
        one.incremental_addresses().collect::<Vec<_>>(),
        [('C', 'V')]
    );
    assert_eq!(one.incremental_axis('U'), None);
    let none = lathe.with_incremental_addresses([]).unwrap();
    assert_eq!(none.incremental_addresses().count(), 0);
    // No dialect but fanuc-turn has one.
    for dialect in built_in() {
        let expected: &[_] = if dialect.name() == "fanuc-turn" {
            &[('X', 'U'), ('Y', 'V'), ('Z', 'W'), ('C', 'H')]
        } else {
            &[]
        };
        let pairs: Vec<_> = dialect.incremental_addresses().collect();
        assert_eq!(pairs, expected, "{}", dialect.name());
    }
}

#[test]
fn an_incremental_address_is_a_letter_for_an_axis_of_the_dialect() {
    let lathe = || shop().with_axes(['X', 'Z']).unwrap();
    assert_eq!(
        kind(lathe().with_incremental_addresses([('Y', 'V')])),
        DialectErrorKind::NotAnAxis('Y')
    );
    assert_eq!(
        kind(lathe().with_incremental_addresses([('X', '1')])),
        DialectErrorKind::InvalidAddress('1')
    );
    assert_eq!(
        kind(lathe().with_incremental_addresses([('*', 'U')])),
        DialectErrorKind::InvalidAddress('*')
    );
    assert_eq!(
        kind(lathe().with_incremental_addresses([('X', 'U'), ('x', 'W')])),
        DialectErrorKind::RepeatedItem('X')
    );
    assert_eq!(
        kind(lathe().with_incremental_addresses([('X', 'U'), ('Z', 'u')])),
        DialectErrorKind::RepeatedItem('U')
    );
    // The axes cannot leave out an axis that has an incremental address.
    let with_u = lathe().with_incremental_addresses([('X', 'U')]).unwrap();
    assert_eq!(
        kind(with_u.clone().with_axes(['Z'])),
        DialectErrorKind::NotAnAxis('X')
    );
    assert!(with_u.with_axes(['X', 'Z', 'C']).is_ok());
}

#[test]
fn an_incremental_address_takes_no_letter_with_another_role() {
    let lathe = || shop().with_axes(['X', 'Z']).unwrap();
    for taken in ['Z', 'N', 'F', 'T', 'H', 'G', 'M', 'O', 'I', 'J', 'K', 'R'] {
        assert_eq!(
            kind(lathe().with_incremental_addresses([('X', taken)])),
            DialectErrorKind::ConflictingRole(taken),
            "{taken}"
        );
    }
    let fanuc = Dialect::fanuc_turn();
    assert_eq!(
        kind(fanuc.clone().with_axes("XYZBCU".chars())),
        DialectErrorKind::ConflictingRole('U')
    );
    assert_eq!(
        kind(fanuc.clone().with_address(WordRole::Feed, 'W')),
        DialectErrorKind::ConflictingRole('W')
    );
    assert_eq!(
        kind(fanuc.with_block_address('V')),
        DialectErrorKind::ConflictingRole('V')
    );
}

// D-1.1: the default feed mode.

#[test]
fn the_default_feed_mode_is_per_revolution_on_fanuc_lathes() {
    for dialect in built_in() {
        let mode = if dialect.name() == "fanuc-turn" {
            FeedMode::PerRevolution
        } else {
            FeedMode::PerMinute
        };
        assert_eq!(dialect.default_feed_mode(), mode, "{}", dialect.name());
    }
    let lathe = shop().with_default_feed_mode(FeedMode::PerRevolution);
    assert_eq!(lathe.default_feed_mode(), FeedMode::PerRevolution);
    assert_eq!(
        lathe
            .with_default_feed_mode(FeedMode::PerMinute)
            .default_feed_mode(),
        FeedMode::PerMinute
    );
}

// D-2.3 Every builder.

#[test]
fn a_dialect_built_from_its_parts_equals_the_original() {
    for dialect in built_in() {
        let mut rebuilt = shop()
            .with_paren_comments(dialect.paren_comments())
            .with_semicolon_comments(dialect.semicolon_comments())
            .with_skip_mark(dialect.skip_mark())
            .and_then(|d| d.with_program_delimiters(dialect.program_delimiters()))
            .and_then(|d| d.with_axes(dialect.axes()))
            .unwrap()
            .with_absolute_arc_centres(dialect.absolute_arc_centres());
        for &role in WordRole::ALL {
            rebuilt = rebuilt.with_address(role, dialect.address(role)).unwrap();
        }
        for (address, code, _) in shop().codes().collect::<Vec<_>>() {
            rebuilt = rebuilt.without_code(address, code).unwrap();
        }
        for (address, code, entry) in dialect.codes() {
            rebuilt = rebuilt.with_code(address, code, entry.clone()).unwrap();
        }
        for address in ['G', 'M'] {
            rebuilt = rebuilt
                .with_complete_table(address, dialect.has_complete_table(address))
                .unwrap();
        }
        for units in [Units::Millimetre, Units::Inch] {
            rebuilt = rebuilt
                .with_arc_tolerance(units, dialect.arc_tolerance(units))
                .and_then(|d| d.with_radius_tolerance(units, dialect.radius_tolerance(units)))
                .unwrap();
        }
        let rebuilt = rebuilt
            .with_default_units(dialect.default_units())
            .with_default_plane(dialect.default_plane())
            .with_default_feed_mode(dialect.default_feed_mode())
            .with_incremental_addresses(dialect.incremental_addresses())
            .unwrap();
        assert!(rebuilt.codes().eq(dialect.codes()), "{}", dialect.name());
        assert!(
            rebuilt
                .incremental_addresses()
                .eq(dialect.incremental_addresses()),
            "{}",
            dialect.name()
        );
        assert_eq!(rebuilt.default_feed_mode(), dialect.default_feed_mode());
    }
}

// M-1.1 with several effects: every effect of a code applies.

#[cfg(feature = "state")]
#[test]
fn every_effect_of_a_code_applies() {
    use nclex::program::Program;
    use nclex::state::states;

    let end = Code::new()
        .with_effect(Effect::Spindle(Spindle::Stopped))
        .and_then(|c| c.with_effect(Effect::Coolant(false)))
        .unwrap();
    let shop = shop().with_code('M', dec("30"), end).unwrap();
    let program = Program::new("M8\nS100 M3\nM30\n", shop).unwrap();
    let (_, last) = states(&program).last().unwrap();
    assert_eq!(last.spindle(), Spindle::Stopped);
    assert!(!last.coolant());
}

// D-1.1: the default units and plane.

#[test]
fn the_default_units_and_plane_of_the_built_in_dialects() {
    for name in Dialect::BUILT_IN {
        let dialect = Dialect::built_in(name).unwrap();
        assert_eq!(dialect.default_units(), Units::Millimetre, "{name}");
        let plane = if name == "fanuc-turn" {
            Plane::ZX
        } else {
            Plane::XY
        };
        assert_eq!(dialect.default_plane(), plane, "{name}");
    }
}

#[test]
fn the_default_units_and_plane_can_be_set() {
    let shop = shop();
    assert_eq!(
        (shop.default_units(), shop.default_plane()),
        (Units::Millimetre, Plane::XY)
    );
    let lathe = shop
        .with_default_units(Units::Inch)
        .with_default_plane(Plane::ZX);
    assert_eq!(
        (lathe.default_units(), lathe.default_plane()),
        (Units::Inch, Plane::ZX)
    );
}
