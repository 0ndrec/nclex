//! The state of a line and walking a program (state specification, sections 2
//! and 3).
#![cfg(feature = "state")]

use nclex::dialect::{Code, Dialect};
use nclex::modal::{
    Compensation, Distance, Effect, FeedMode, LengthCompensation, Motion, Plane, Spindle, Units,
};
use nclex::number::Decimal;
use nclex::program::Program;
use nclex::state::{State, states, states_in};

fn d(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn program(source: &str) -> Program {
    Program::new(source, Dialect::fanuc_mill()).unwrap()
}

/// The state of every line of `source`.
fn walk(source: &str) -> Vec<State> {
    states(&program(source)).map(|(_, state)| state).collect()
}

/// The state of the last line of `source`.
fn last(source: &str) -> State {
    walk(source).pop().unwrap()
}

fn position(state: &State, axis: char) -> Option<String> {
    state.position(axis).map(|v| v.to_string())
}

#[test]
fn m_2_2_the_initial_state() {
    let state = State::initial(&Dialect::fanuc_mill());
    assert_eq!(state.motion(), None);
    assert_eq!(state.plane(), Plane::XY);
    assert_eq!(state.distance(), Distance::Absolute);
    assert_eq!(state.compensation(), Compensation::Off);
    assert_eq!(state.length_compensation(), LengthCompensation::Off);
    assert_eq!(state.units(), Units::Millimetre);
    assert_eq!(state.feed_mode(), FeedMode::PerMinute);
    assert_eq!(
        (state.tool(), state.radius_offset(), state.length_offset()),
        (None, None, None)
    );
    assert_eq!((state.feed(), state.speed()), (None, None));
    assert_eq!(state.spindle(), Spindle::Stopped);
    assert!(!state.coolant());
    for axis in "XYZABC".chars() {
        assert_eq!((state.start(axis), state.position(axis)), (None, None));
    }
    assert!(!state.moves());
}

#[test]
fn m_2_2_the_initial_plane_and_units_are_the_dialects() {
    let lathe = State::initial(&Dialect::fanuc_turn());
    assert_eq!(
        (lathe.plane(), lathe.units()),
        (Plane::ZX, Units::Millimetre)
    );
    let shop = Dialect::new("shop")
        .unwrap()
        .with_default_units(Units::Inch)
        .with_default_plane(Plane::YZ);
    let state = State::initial(&shop);
    assert_eq!((state.plane(), state.units()), (Plane::YZ, Units::Inch));
    // No code is read for it: not `G17`, whatever its effects.
    let g17 = "17".parse().unwrap();
    let zx = nclex::dialect::Code::new()
        .with_effect(nclex::modal::Effect::Plane(Plane::ZX))
        .unwrap();
    let odd = Dialect::new("odd")
        .unwrap()
        .with_code('G', g17, zx)
        .unwrap();
    assert_eq!(State::initial(&odd).plane(), Plane::XY);
    let none = Dialect::new("none")
        .unwrap()
        .without_code('G', g17)
        .unwrap()
        .with_default_plane(Plane::ZX);
    assert_eq!(State::initial(&none).plane(), Plane::ZX);
}

#[test]
fn m_2_2_the_lines_before_a_code_are_in_the_dialects_modes() {
    let program = Program::new("G0 X1\nG20 G17\nG0 X2\n", Dialect::fanuc_turn()).unwrap();
    let modes: Vec<_> = states(&program)
        .map(|(_, state)| (state.plane(), state.units()))
        .collect();
    assert_eq!(
        modes,
        [
            (Plane::ZX, Units::Millimetre),
            (Plane::XY, Units::Inch),
            (Plane::XY, Units::Inch),
        ]
    );
}

#[test]
fn m_2_3_a_program_has_one_state_per_line() {
    let source = "%\nO1000\nG0 X1\n\n(done)\n%";
    assert_eq!(walk(source).len(), program(source).line_count());
}

#[test]
fn m_2_3_modal_words_apply_to_their_own_block() {
    let states = walk("G90 X5\nG91 X1\nX1\nG90 X0");
    let x: Vec<_> = states.iter().map(|s| position(s, 'X')).collect();
    assert_eq!(
        x,
        [Some("5"), Some("6"), Some("7"), Some("0")].map(|v| v.map(String::from))
    );
    assert_eq!(states[1].distance(), Distance::Incremental);
}

#[test]
fn m_2_4_lines_without_effect_settle_the_start() {
    let states = walk("G0 X1\nX2\n(note)\n\nN10\n%\nX3");
    for (i, state) in states.iter().enumerate() {
        let moved = i == 0 || i == 1 || i == 6;
        assert_eq!(state.start('X') != state.position('X'), moved, "line {i}");
    }
    assert_eq!(states[1].start('X'), Some(d("1")));
    assert_eq!(states[2].start('X'), Some(d("2")));
    assert_eq!(states[6].start('X'), Some(d("2")));
}

#[test]
fn m_2_5_motion_modes_and_canned_cycles() {
    assert_eq!(last("G0").motion(), Some(Motion::Rapid));
    assert_eq!(last("G1").motion(), Some(Motion::Linear));
    assert_eq!(last("G02").motion(), Some(Motion::ArcClockwise));
    assert_eq!(last("g3").motion(), Some(Motion::ArcCounterClockwise));
    assert_eq!(last("G81 Z-5 R1").motion(), Some(Motion::Cycle(81)));
    assert_eq!(last("G81 Z-5 R1\nG80").motion(), None);
    assert_eq!(last("G0\nG17").motion(), Some(Motion::Rapid));
}

#[test]
fn m_2_5_a_later_word_overrides_an_earlier_one() {
    assert_eq!(last("G0 G1").motion(), Some(Motion::Linear));
    assert_eq!(last("G41 G40").compensation(), Compensation::Off);
    assert_eq!(last("M3 M5").spindle(), Spindle::Stopped);
}

#[test]
fn m_2_5_length_compensation() {
    assert_eq!(
        last("G43 H1 Z5").length_compensation(),
        LengthCompensation::Positive
    );
    assert_eq!(
        last("G44 H1 Z5").length_compensation(),
        LengthCompensation::Negative
    );
    assert_eq!(
        last("G43 H1 Z5\nG0 X1").length_compensation(),
        LengthCompensation::Positive
    );
    assert_eq!(
        last("G43 H1 Z5\nG49").length_compensation(),
        LengthCompensation::Off
    );
    // A tool change and a program end change no state.
    let before = last("G43 H1 Z5 M3 T2");
    let after = last("G43 H1 Z5 M3 T2\nM6");
    assert_eq!(after.length_compensation(), before.length_compensation());
    assert_eq!(
        (after.tool(), after.spindle()),
        (before.tool(), before.spindle())
    );
    assert_eq!(
        last("G43 H1 Z5\nM2").length_compensation(),
        LengthCompensation::Positive
    );
}

#[test]
fn m_2_5_codes_are_integers() {
    assert_eq!(last("G1.0").motion(), Some(Motion::Linear));
    assert_eq!(last("G0\nG1.5").motion(), Some(Motion::Rapid));
    assert_eq!(last("G0\nG#1").motion(), Some(Motion::Rapid));
    assert_eq!(last("G0\nG54.1 P1").motion(), Some(Motion::Rapid));
    assert_eq!(last("M3.0").spindle(), Spindle::Clockwise);
}

#[test]
fn m_2_5_every_modal_group() {
    let state = last("G18 G91 G42 G20 G95 M4 M8");
    assert_eq!(state.plane(), Plane::ZX);
    assert_eq!(state.distance(), Distance::Incremental);
    assert_eq!(state.compensation(), Compensation::Right);
    assert_eq!(state.units(), Units::Inch);
    assert_eq!(state.feed_mode(), FeedMode::PerRevolution);
    assert_eq!(state.spindle(), Spindle::CounterClockwise);
    assert!(state.coolant());
    let state = last("G18 G91 G42 G20 G95 M4 M8\nG19 G90 G41 G21 G94 M3 M9");
    assert_eq!(state.plane(), Plane::YZ);
    assert_eq!(state.distance(), Distance::Absolute);
    assert_eq!(state.compensation(), Compensation::Left);
    assert_eq!(state.units(), Units::Millimetre);
    assert_eq!(state.feed_mode(), FeedMode::PerMinute);
    assert_eq!(state.spindle(), Spindle::Clockwise);
    assert!(!state.coolant());
    for stop in ["M2", "M5", "M19", "M30"] {
        assert_eq!(last(&format!("M3\n{stop}")).spindle(), Spindle::Stopped);
    }
}

#[test]
fn m_2_5_tool_and_offsets_are_integers_or_unknown() {
    let state = last("T3 D13 H3.0");
    assert_eq!(
        (state.tool(), state.radius_offset(), state.length_offset()),
        (Some(3), Some(13), Some(3))
    );
    for changed in ["T1.5", "T#1", "T[#1+1]", "T12345678901234567890"] {
        assert_eq!(last(&format!("T3\n{changed}")).tool(), None, "{changed}");
    }
    assert_eq!(last("T-2").tool(), Some(-2));
}

#[test]
fn m_2_5_feed_and_speed_are_numbers() {
    let state = last("F150.5 S1200");
    assert_eq!(state.feed(), Some(d("150.5")));
    assert_eq!(state.speed(), Some(d("1200")));
    // Both stay in effect until the next word.
    let state = last("F150.5 S1200\nG1 X1");
    assert_eq!(state.feed(), Some(d("150.5")));
    assert_eq!(state.speed(), Some(d("1200")));
}

#[test]
fn m_2_5_a_feed_or_speed_that_is_not_a_number_is_unknown() {
    for value in [
        "#1",
        "-#1",
        "#[#2]",
        "[#1+2]",
        "[100]",
        "12345678901234567890",
    ] {
        let state = last(&format!("F100 S1200\nF{value}"));
        assert_eq!((state.feed(), state.speed()), (None, Some(d("1200"))));
        let state = last(&format!("F100 S1200\nS{value}"));
        assert_eq!((state.feed(), state.speed()), (Some(d("100")), None));
        let state = last(&format!("F100 S1200\nf{value} s{value}"));
        assert_eq!((state.feed(), state.speed()), (None, None), "{value}");
        // Unknown until the next number.
        let state = last(&format!("F100 S1200\nF{value} S{value}\nX1\nF80 S900"));
        assert_eq!(state.feed(), Some(d("80")), "{value}");
        assert_eq!(state.speed(), Some(d("900")), "{value}");
    }
}

#[test]
fn m_2_5_the_last_feed_or_speed_word_of_a_line_decides() {
    let state = last("F100 F#1 S500 S#2");
    assert_eq!((state.feed(), state.speed()), (None, None));
    let state = last("F#1 F100 S#2 S500");
    assert_eq!(
        (state.feed(), state.speed()),
        (Some(d("100")), Some(d("500")))
    );
}

#[test]
fn m_2_5_only_the_words_of_lines_with_effect_make_a_feed_unknown() {
    // A comment, a header line, another address, a macro statement.
    for line in ["(F#1 S#1)", "F#1 S#1 %", "E#1", "#1=2", "IF[#1GT0]GOTO1"] {
        let state = last(&format!("F100 S500\n{line}"));
        assert_eq!(state.feed(), Some(d("100")), "{line}");
        assert_eq!(state.speed(), Some(d("500")), "{line}");
    }
    // A skipped block has its words (M-2.3).
    let state = last("F100 S500\n/F#1 S#1");
    assert_eq!((state.feed(), state.speed()), (None, None));
}

#[test]
fn m_2_5_a_code_with_an_expression_changes_no_mode() {
    let before = "G1 G91 G18 G95 M3 M8 F100 S500";
    // `E1` is a word without effect.
    let expected = last(&format!("{before}\nE1"));
    for word in ["G#1", "G[#1+90]", "M#1", "M[5]", "G0.5"] {
        assert_eq!(last(&format!("{before}\n{word}")), expected, "{word}");
    }
}

/// The known limit of M-2.6: the arguments of a macro call are read as words,
/// as those of a lathe's cycle are.
#[test]
fn m_2_6_the_arguments_of_a_call_are_read_as_words() {
    let state = last("S900 M3 F100 T1\nG65 P9010 X10. F300 S50 T5 M5");
    assert_eq!(state.feed(), Some(d("300")));
    assert_eq!(state.speed(), Some(d("50")));
    assert_eq!(state.tool(), Some(5));
    assert_eq!(state.spindle(), Spindle::Stopped);
    assert_eq!(state.position('X'), None);
}

#[test]
fn m_2_5_the_dialect_names_the_feed_and_speed_words() {
    use nclex::dialect::WordRole;
    let dialect = Dialect::new("shop")
        .unwrap()
        .with_address(WordRole::Feed, 'E')
        .unwrap()
        .with_address(WordRole::Speed, 'Q')
        .unwrap();
    let of = |source: &str| {
        let program = Program::new(source, dialect.clone()).unwrap();
        let (_, state) = states(&program).last().unwrap();
        (state.feed(), state.speed())
    };
    assert_eq!(of("E100 Q500\nF#1 S#1"), (Some(d("100")), Some(d("500"))));
    assert_eq!(of("E100 Q500\nE#1"), (None, Some(d("500"))));
    assert_eq!(of("E100 Q500\nQ#1"), (Some(d("100")), None));
}

#[test]
fn m_2_5_the_dialect_names_the_word_addresses() {
    use nclex::dialect::WordRole;
    let dialect = Dialect::new("shop")
        .unwrap()
        .with_address(WordRole::Tool, 'Q')
        .unwrap();
    let program = Program::new("T5 Q7", dialect).unwrap();
    let (_, state) = states(&program).last().unwrap();
    assert_eq!(state.tool(), Some(7));
}

#[test]
fn m_2_6_positions() {
    let state = last("G0 X1 Y2.50 Z-3");
    assert_eq!(position(&state, 'X').as_deref(), Some("1"));
    assert_eq!(position(&state, 'Y').as_deref(), Some("2.50"));
    assert_eq!(position(&state, 'Z').as_deref(), Some("-3"));
    assert_eq!(state.position('A'), None);
    assert_eq!(state.position('U'), None, "not an axis of fanuc-mill");
    assert_eq!(last("G0 X1 U5").position('U'), None);
    assert_eq!(last("G0 x1").position('X'), Some(d("1")));
}

#[test]
fn m_2_6_unknown_positions() {
    assert_eq!(last("G91 X1").position('X'), None);
    assert_eq!(last("X5\nG28 X0").position('X'), None);
    assert_eq!(last("X5\nX#1").position('X'), None);
    assert_eq!(last("X5\nX[#1+2]").position('X'), None);
    assert_eq!(last("X5\nX12345678901234567890").position('X'), None);
    let state = last("X5 Y5\nG28 X0\nY6");
    assert_eq!(state.position('X'), None);
    assert_eq!(state.position('Y'), Some(d("6")));
    assert_eq!(last("X5\nG28 X0\nG90 X1").position('X'), Some(d("1")));
}

#[test]
fn m_2_6_incremental_sums_are_exact_or_unknown() {
    assert_eq!(
        position(&last("X0.1\nG91 X0.2"), 'X').as_deref(),
        Some("0.3")
    );
    assert_eq!(
        last("X999999999999999999\nG91 X1").position('X'),
        None,
        "M-5.1"
    );
}

#[test]
fn m_2_6_codes_after_the_coordinates_still_apply_to_them() {
    // Positions are computed after every word of the block (M-2.6).
    assert_eq!(last("X5\nX1 G91").position('X'), Some(d("6")));
    assert_eq!(last("G91\nX1 G90").position('X'), Some(d("1")));
    assert_eq!(last("X5\nX0 G28").position('X'), None);
    assert_eq!(last("X5\nX0 G28 G90").position('X'), None);
    let state = last("X5 Y5\nX1 Y2 G91 G28");
    assert_eq!((state.position('X'), state.position('Y')), (None, None));
    assert_eq!(state.start('X'), Some(d("5")));
}

#[test]
fn m_2_6_repeated_axis_words_apply_in_order() {
    assert_eq!(last("X5 X7").position('X'), Some(d("7")));
    let state = last("X5\nG91 X1 X1");
    assert_eq!(state.position('X'), Some(d("7")));
    assert_eq!(state.start('X'), Some(d("5")));
}

#[test]
fn m_2_7_motion_lines() {
    let states = walk("X1\nG0 X1\nG17\nY2\nM3\nG80 X5");
    let moves: Vec<_> = states.iter().map(State::moves).collect();
    assert_eq!(moves, [false, true, false, true, false, false]);
}

/// `fanuc-mill` with `G4` `no-move`, `G65` `call` and `G92` `set-position`
/// (D-1.4), whatever its built-in data gives these codes.
fn axis_words_dialect() -> Dialect {
    [
        ("4", Effect::NoMove),
        ("65", Effect::Call),
        ("92", Effect::SetPosition),
    ]
    .into_iter()
    .fold(Dialect::fanuc_mill(), |dialect, (code, effect)| {
        let entry = Code::new().with_effect(effect).unwrap();
        dialect.with_code('G', d(code), entry).unwrap()
    })
}

/// The state of every line of `source` in [`axis_words_dialect`].
fn walk_axis_words(source: &str) -> Vec<State> {
    let program = Program::new(source, axis_words_dialect()).unwrap();
    states(&program).map(|(_, state)| state).collect()
}

fn last_axis_words(source: &str) -> State {
    walk_axis_words(source).pop().unwrap()
}

#[test]
fn m_2_6_no_move_moves_no_axis() {
    let state = last_axis_words("G1 X5 Y5 F100\nG4 X2.");
    assert_eq!(
        (state.position('X'), state.position('Y')),
        (Some(d("5")), Some(d("5")))
    );
    assert_eq!(state.start('X'), Some(d("5")));
    assert_eq!(state.motion(), Some(Motion::Linear));
    // Whatever the distance mode and the values.
    let state = last_axis_words("G0 X5\nG91 G4 X2. Z#1");
    assert_eq!(
        (state.position('X'), state.position('Z')),
        (Some(d("5")), None)
    );
    assert_eq!(state.distance(), Distance::Incremental);
}

#[test]
fn m_2_6_a_call_leaves_every_axis_unknown() {
    let state = last_axis_words("G0 X5 Y5 Z5 A0\nG65 P9810 X1. Y2.");
    for axis in "XYZABC".chars() {
        assert_eq!(state.position(axis), None, "{axis}");
    }
    assert_eq!(
        (state.start('X'), state.start('A')),
        (Some(d("5")), Some(d("0")))
    );
    // Without axis words too.
    assert_eq!(last_axis_words("G0 X5\nG65 P9810").position('X'), None);
    // A later line moves from there.
    let state = last_axis_words("G0 X5 Y5\nG65 P9810\nG0 X1");
    assert_eq!(
        (state.position('X'), state.position('Y')),
        (Some(d("1")), None)
    );
    // Modes stay as they were.
    let state = last_axis_words("G91 G1 X5 F100\nG65 P9810");
    assert_eq!(
        (state.motion(), state.distance()),
        (Some(Motion::Linear), Distance::Incremental)
    );
}

#[test]
fn m_2_6_set_position_whatever_the_distance_mode() {
    let state = last_axis_words("G0 X5 Y5\nG91 G92 X0 Y1.5");
    assert_eq!(
        (state.position('X'), state.position('Y')),
        (Some(d("0")), Some(d("1.5")))
    );
    assert_eq!(state.start('X'), Some(d("5")));
    // From an unknown position, and the next move from there.
    assert_eq!(last_axis_words("G92 X0").position('X'), Some(d("0")));
    let state = last_axis_words("G0 X5\nG92 X0\nG91 G1 X10 F100");
    assert_eq!(state.position('X'), Some(d("10")));
    // A value that is not a number.
    assert_eq!(last_axis_words("G0 X5\nG92 X#1").position('X'), None);
}

#[test]
fn m_2_5_the_last_code_of_the_axis_words_group_decides() {
    assert_eq!(
        last_axis_words("G0 X5\nG28 G4 X0").position('X'),
        Some(d("5"))
    );
    assert_eq!(last_axis_words("G0 X5\nG4 G28 X0").position('X'), None);
    assert_eq!(
        last_axis_words("G0 X5\nG4 G92 X0").position('X'),
        Some(d("0"))
    );
    assert_eq!(last_axis_words("G0 X5\nG92 G65 X0").position('X'), None);
}

#[test]
fn m_2_7_lines_whose_axis_words_are_not_a_move() {
    let states = walk_axis_words("G1 X1 F100\nG4 X2.\nG65 P1 X1\nG92 X0\nX3\nG28 X0");
    let moves: Vec<_> = states.iter().map(State::moves).collect();
    assert_eq!(moves, [true, false, false, false, true, true]);
}

#[test]
fn m_3_1_a_range_starts_from_the_state_before_it() {
    let source = "G0 X1\nG91\nX1\nX1\nT4\nX1";
    let program = program(source);
    let indexed = |(line, state): (nclex::program::Line<'_>, State)| (line.index(), state);
    let whole: Vec<_> = states(&program).map(indexed).collect();
    for start in 0..=program.line_count() {
        for end in start..=program.line_count() + 1 {
            let ranged: Vec<_> = states_in(&program, start..end).map(indexed).collect();
            let expected: Vec<_> = whole
                .iter()
                .filter(|(index, _)| (start..end).contains(index))
                .cloned()
                .collect();
            assert_eq!(ranged, expected, "{start}..{end}");
        }
    }
}

#[test]
fn m_3_4_states_can_be_read_without_copying() {
    let program = program("G0 X1\nX2");
    let mut walk = states(&program);
    let mut x = Vec::new();
    while let Some(line) = walk.advance() {
        x.push((line.index(), walk.state().position('X')));
    }
    assert_eq!(x, [(0, Some(d("1"))), (1, Some(d("2")))]);
}

mod known {
    use super::d;
    use nclex::dialect::{Dialect, WordRole};
    use nclex::lex::{LineKind, TokenKind, Value};
    use nclex::number::Decimal;
    use nclex::program::{Line, Program};
    use nclex::state::states;
    use proptest::prelude::*;

    /// The value of the last word of `line` with `address`, if it has one.
    fn last_word(line: Line<'_>, address: Option<char>) -> Option<Value<'_>> {
        line.tokens()
            .filter_map(|token| match token.kind() {
                TokenKind::Word { address: a, value } if Some(a) == address => Some(value),
                _ => None,
            })
            .last()
    }

    /// The value as M-2.5 reads it: a number, or unknown.
    fn number(value: Value<'_>) -> Option<Decimal> {
        match value {
            Value::Number(number) => Some(number),
            _ => None,
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        /// The feed and the speed are the number of the last word for them, and
        /// unknown when that word is not a number: never the number of a word
        /// that is no longer in effect (M-2.5).
        #[test]
        fn m_2_5_a_known_feed_or_speed_is_the_last_word_s(
            source in "((F|S|E|f|s)(#1|\\[#2\\*3\\]|100|2\\.5|1234567890123456789)|G1|G#1|M3|X1|\\(F9 S9\\)|/|%|O1| |\n){0,60}",
            by_e in any::<bool>(),
        ) {
            let mut dialect = Dialect::fanuc_mill();
            if by_e {
                dialect = dialect.with_address(WordRole::Feed, 'E').unwrap();
            }
            let (f, s) = (dialect.address(WordRole::Feed), dialect.address(WordRole::Speed));
            let program = Program::new(source, dialect).unwrap();
            let (mut feed, mut speed) = (None, None);
            for (line, state) in states(&program) {
                if !matches!(
                    line.facts().kind(),
                    LineKind::Blank | LineKind::Comment | LineKind::Header
                ) {
                    feed = last_word(line, f).map_or(feed, number);
                    speed = last_word(line, s).map_or(speed, number);
                }
                prop_assert_eq!(state.feed(), feed, "line {}", line.index());
                prop_assert_eq!(state.speed(), speed, "line {}", line.index());
            }
        }
    }

    #[test]
    fn m_2_5_the_property_sees_known_and_unknown_feeds() {
        let program = Program::new("F100\nF#1\nX1", Dialect::fanuc_mill()).unwrap();
        let words: Vec<_> = program
            .lines()
            .map(|line| last_word(line, Some('F')))
            .collect();
        assert_eq!(
            words,
            [
                Some(Value::Number(d("100"))),
                Some(Value::Expression("#1")),
                None
            ]
        );
    }
}
