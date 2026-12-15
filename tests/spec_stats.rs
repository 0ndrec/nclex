//! Statistics (statistics specification): lines by kind and terminator, the
//! codes used, the tools, feeds and speeds, and the words left out; with the
//! modal state, the extent of each axis, the path lengths, and the motion
//! lines by units and feed mode.

use nclex::dialect::{Dialect, WordRole};
use nclex::lex::{LineKind, TokenKind, Value};
use nclex::modal::Effect;
use nclex::number::Decimal;
use nclex::program::{Line, Program};
use nclex::stats::{Statistics, statistics};
use proptest::prelude::*;

fn program(source: &str) -> Program {
    Program::new(source, Dialect::fanuc_mill()).unwrap()
}

/// Codes as `(address, code, uses)`, the code printed.
fn codes(stats: &Statistics) -> Vec<(char, String, usize)> {
    stats
        .codes()
        .iter()
        .map(|(&(address, code), &uses)| (address, code.to_string(), uses))
        .collect()
}

/// The words left out of codes, tools, feeds and speeds.
fn left_out(stats: &Statistics) -> [usize; 4] {
    [
        stats.codes_left_out(),
        stats.tools_left_out(),
        stats.feeds_left_out(),
        stats.speeds_left_out(),
    ]
}

/// A range of decimals as printed.
fn printed(range: Option<std::ops::RangeInclusive<Decimal>>) -> Option<(String, String)> {
    range.map(|range| (range.start().to_string(), range.end().to_string()))
}

const KINDS: [LineKind; 7] = [
    LineKind::Blank,
    LineKind::Header,
    LineKind::Comment,
    LineKind::Motion,
    LineKind::Prep,
    LineKind::MCode,
    LineKind::Other,
];

#[test]
fn t1_1_adding_lines_gives_the_statistics() {
    let program = program("O1\nG90 G0 X1 F100\nT2 M6\nS800 M3\n(END)\nM30");
    let mut added = Statistics::new();
    for line in program.lines() {
        added.add(line);
    }
    assert_eq!(added, statistics(program.lines()));
    assert_eq!(Statistics::default(), Statistics::new());
}

#[test]
fn t1_1_the_statistics_of_no_lines() {
    let program = program("G0 X1 F100 T1\n");
    let none = statistics(program.lines_in(5..9));
    assert_eq!(none, Statistics::new());
    assert_eq!(none.lines(), 0);
    assert!(KINDS.iter().all(|&kind| none.lines_of_kind(kind) == 0));
    assert!(none.codes().is_empty() && none.tools().is_empty());
    assert!(none.feeds().is_none() && none.speeds().is_none());
    assert_eq!(left_out(&none), [0; 4]);
    // L-1.2: the empty program has one line, blank.
    let empty = statistics(self::program("").lines());
    assert_eq!(
        (empty.lines(), empty.lines_of_kind(LineKind::Blank)),
        (1, 1)
    );
}

#[test]
fn t1_2_lines_by_kind() {
    let stats =
        statistics(program("%\nO1000\n(PART)\nG90 G17\nG0 X1\nM3 S1000\n\nT1\n%\n").lines());
    assert_eq!(stats.lines(), 9);
    let counts: Vec<_> = KINDS
        .iter()
        .map(|&kind| stats.lines_of_kind(kind))
        .collect();
    assert_eq!(counts, [1, 3, 1, 1, 1, 1, 1]);
}

#[test]
fn t1_3_lines_by_terminator() {
    let stats = statistics(program("G0 X1\nG0 X2\r\nG0 X3\rG0 X4\n\n").lines());
    let ends: Vec<_> = ["\n", "\r\n", "\r", ""]
        .iter()
        .map(|end| stats.lines_ending_with(end))
        .collect();
    assert_eq!(ends, [3, 1, 1, 0]);
    assert_eq!(stats.lines_ending_with("x"), 0);
    let last = statistics(program("G0 X1\nM30").lines());
    assert_eq!(
        (last.lines_ending_with("\n"), last.lines_ending_with("")),
        (1, 1)
    );
}

#[test]
fn t2_1_codes_by_address_and_value() {
    let stats = statistics(
        program(
            "G1 X1\nG01 X2\nG1.0 X3\nM3\nG54.10\nG54.1\nG#1\n(G2)\nM30\nG-1\nG1234567890123456789\n/G0\nm3\n",
        )
        .lines(),
    );
    assert_eq!(
        codes(&stats),
        [
            ('G', "-1".into(), 1),
            ('G', "0".into(), 1),
            ('G', "1".into(), 3),
            ('G', "54.1".into(), 2),
            ('M', "3".into(), 2),
            ('M', "30".into(), 1),
        ]
    );
    let one: Decimal = "1".parse().unwrap();
    assert_eq!(stats.codes().get(&('G', one)), Some(&3));
}

#[test]
fn t2_2_tools_in_the_order_they_are_named() {
    let stats = statistics(program("T5 M6\nT1\nT5\nT1.5\nT#1\nT03 M6\n(T9)\nt1\n").lines());
    assert_eq!(stats.tools(), [5, 1, 3]);
    // M-1.2: the address is the dialect's.
    let shop = Dialect::new("shop")
        .unwrap()
        .with_address(WordRole::Tool, 'Q')
        .unwrap();
    let program = Program::new("Q7\nT8\n", shop).unwrap();
    assert_eq!(statistics(program.lines()).tools(), [7]);
}

#[test]
fn t2_3_feeds_and_speeds() {
    let stats =
        statistics(program("G1 X1 F300\nF100.0\nF#1\nF100\nF1500.\nS1000\nS800\nS#2\n").lines());
    assert_eq!(
        printed(stats.feeds()),
        Some(("100.0".into(), "1500".into()))
    );
    assert_eq!(printed(stats.speeds()), Some(("800".into(), "1000".into())));
    let none = statistics(program("G0 X1\nF#1\n").lines());
    assert_eq!((none.feeds(), none.speeds()), (None, None));
    // M-1.2: the addresses are the dialect's.
    let shop = Dialect::new("shop")
        .unwrap()
        .with_address(WordRole::Feed, 'E')
        .unwrap();
    let program = Program::new("E20\nF30\n", shop).unwrap();
    assert_eq!(
        printed(statistics(program.lines()).feeds()),
        Some(("20".into(), "20".into()))
    );
}

#[test]
fn t2_4_words_left_out() {
    let stats = statistics(
        program(
            "G#1 X1\nG1 F#2\nT#3\nT1.5\nT2\nF100\nS#4\nS[#5*2]\nG1234567890123456789\nM#6\n(F#7 T#8)\n/F#9\nM3 S800\n",
        )
        .lines(),
    );
    assert_eq!(left_out(&stats), [3, 2, 2, 2]);
    // Each G and M word uses a code or is left out.
    let uses: usize = stats.codes().values().sum();
    assert_eq!(uses + stats.codes_left_out(), 5);
    let none = statistics(program("G1 X1 T1 F100 S800\n").lines());
    assert_eq!(left_out(&none), [0; 4]);
    // M-1.2: the addresses are the dialect's.
    let shop = Dialect::new("shop")
        .unwrap()
        .with_address(WordRole::Feed, 'E')
        .unwrap();
    let program = Program::new("E#1\nF#2\n", shop).unwrap();
    assert_eq!(statistics(program.lines()).feeds_left_out(), 1);
}

/// The statistics of `lines`, from decoded tokens, by the rules alone.
fn reference<'p>(lines: impl Iterator<Item = Line<'p>>) -> Reference {
    let dialect = Dialect::fanuc_mill();
    let mut r = Reference::default();
    for line in lines {
        r.lines += 1;
        r.kinds[KINDS
            .iter()
            .position(|&k| k == line.facts().kind())
            .unwrap()] += 1;
        let end = ["\n", "\r\n", "\r", ""]
            .iter()
            .position(|&e| e == line.terminator())
            .unwrap();
        r.ends[end] += 1;
        // A speed word on a line with a speed-limit code is a limit, not a
        // speed (T-2.3).
        let limit = line.tokens().any(|token| match token.kind() {
            TokenKind::Word {
                address: address @ ('G' | 'M'),
                value: Value::Number(value),
            } => value
                .to_i64()
                .and_then(|code| u16::try_from(code).ok())
                .is_some_and(|code| dialect.effects(address, code).contains(Effect::SpeedLimit)),
            _ => false,
        });
        let speed = dialect.address(WordRole::Speed).filter(|_| !limit);
        for token in line.tokens() {
            let TokenKind::Word { address, value } = token.kind() else {
                continue;
            };
            let Value::Number(value) = value else {
                for (at, left) in [
                    address == 'G' || address == 'M',
                    Some(address) == dialect.address(WordRole::Tool),
                    Some(address) == dialect.address(WordRole::Feed),
                    Some(address) == speed,
                ]
                .into_iter()
                .enumerate()
                {
                    r.left_out[at] += usize::from(left);
                }
                continue;
            };
            if address == 'G' || address == 'M' {
                let code = value.to_string();
                let code = if code.contains('.') {
                    code.trim_end_matches('0').trim_end_matches('.').to_owned()
                } else {
                    code
                };
                match r
                    .codes
                    .iter_mut()
                    .find(|(a, c, _)| *a == address && *c == code)
                {
                    Some(entry) => entry.2 += 1,
                    None => r.codes.push((address, code, 1)),
                }
            }
            if Some(address) == dialect.address(WordRole::Tool) {
                match value.to_i64() {
                    Some(tool) if !r.tools.contains(&tool) => r.tools.push(tool),
                    Some(_) => {}
                    None => r.left_out[1] += 1,
                }
            }
            for (letter, range) in [
                (dialect.address(WordRole::Feed), &mut r.feeds),
                (speed, &mut r.speeds),
            ] {
                if Some(address) == letter {
                    *range = Some(match *range {
                        None => (value, value),
                        Some((low, high)) => (
                            if value < low { value } else { low },
                            if value > high { value } else { high },
                        ),
                    });
                }
            }
        }
    }
    r.codes.sort_by(|a, b| {
        (a.0, a.1.parse::<Decimal>().unwrap()).cmp(&(b.0, b.1.parse::<Decimal>().unwrap()))
    });
    r
}

#[derive(Debug, Default, PartialEq)]
struct Reference {
    lines: usize,
    kinds: [usize; 7],
    ends: [usize; 4],
    codes: Vec<(char, String, usize)>,
    tools: Vec<i64>,
    feeds: Option<(Decimal, Decimal)>,
    speeds: Option<(Decimal, Decimal)>,
    left_out: [usize; 4],
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// The statistics of any range of lines are those the rules give, read
    /// from decoded tokens (T-1, T-2), feeds and speeds kept as written.
    #[test]
    fn the_statistics_follow_the_rules(
        text in "(G[0-9]{1,2}(\\.[0-9]{1,2})?|m[0-9]|G-1|G#1|M#1|G1234567890123456789|T[0-9](\\.5)?|T#2|F[0-9]{1,3}(\\.0?)?|F#3|S[0-9]{2}|S\\[#4\\]|X1|\\(G9 T9 F#1\\)|%|O1|/|[ \r\n]|\r\n){0,40}",
        first in 0_usize..10,
        len in 0_usize..12,
    ) {
        let program = self::program(&text);
        let range = first..first + len;
        let stats = statistics(program.lines_in(range.clone()));
        let expected = reference(program.lines_in(range));
        let found = Reference {
            lines: stats.lines(),
            kinds: KINDS.map(|kind| stats.lines_of_kind(kind)),
            ends: ["\n", "\r\n", "\r", ""].map(|end| stats.lines_ending_with(end)),
            codes: codes(&stats),
            tools: stats.tools().to_vec(),
            feeds: stats.feeds().map(|r| (*r.start(), *r.end())),
            speeds: stats.speeds().map(|r| (*r.start(), *r.end())),
            left_out: left_out(&stats),
        };
        prop_assert_eq!(&found, &expected);
        // Kept as written: the earlier of equal values.
        let print = |r: Option<(Decimal, Decimal)>| r.map(|(a, b)| (a.to_string(), b.to_string()));
        prop_assert_eq!(print(found.feeds), print(expected.feeds));
        prop_assert_eq!(print(found.speeds), print(expected.speeds));
        prop_assert_eq!(found.kinds.iter().sum::<usize>(), found.lines);
        prop_assert_eq!(found.ends.iter().sum::<usize>(), found.lines);
    }
}

#[cfg(feature = "state")]
mod motion {
    use super::*;
    use nclex::modal::{FeedMode, Motion, Units};
    use nclex::path::path_lengths;
    use nclex::state::states;
    use nclex::stats::{MotionStatistics, motion_statistics};

    fn extent(stats: &MotionStatistics, axis: char) -> Option<(String, String)> {
        printed(stats.extent(axis))
    }

    /// Motion lines in millimetres and in inches, and lines fed per minute
    /// and per revolution.
    fn modes(stats: &MotionStatistics) -> [usize; 4] {
        [
            stats.moves_in(Units::Millimetre),
            stats.moves_in(Units::Inch),
            stats.feed_moves_in(FeedMode::PerMinute),
            stats.feed_moves_in(FeedMode::PerRevolution),
        ]
    }

    #[test]
    fn t3_1_adding_lines_gives_the_motion_statistics() {
        let program = program("G90 G0 X1 Y2\nG1 X-3 F100\nG2 X3 R3\nG91 Y5\nM30\n");
        let mut added = MotionStatistics::new(3);
        for (line, state) in states(&program) {
            added.add(line, &state);
        }
        assert_eq!(added, motion_statistics(&program, 3));
    }

    #[test]
    fn t3_1_one_walk_for_both() {
        let program = program("T1 M6\nG90 G0 X1 Y2 S900 M3\nG1 X-3 F100\nM30\n");
        let (mut stats, mut motion) = (Statistics::new(), MotionStatistics::new(3));
        for (line, state) in states(&program) {
            stats.add(line);
            motion.add(line, &state);
        }
        assert_eq!(stats, statistics(program.lines()));
        assert_eq!(motion, motion_statistics(&program, 3));
    }

    #[test]
    fn t3_2_extents_of_the_ends_of_lines() {
        let program = program("G91 X5\nG90 G0 X1.0 Y2\nG1 X-3 F100\nX1\nG91 Y5\nG28 Z0\nG90 Z0\n");
        let stats = motion_statistics(&program, 3);
        // X5 in G91 from an unknown position is unknown; X1.0 comes before X1.
        assert_eq!(extent(&stats, 'X'), Some(("-3".into(), "1.0".into())));
        assert_eq!(extent(&stats, 'y'), Some(("2".into(), "7".into())));
        assert_eq!(extent(&stats, 'Z'), Some(("0".into(), "0".into())));
        assert_eq!(extent(&stats, 'A'), None);
        assert_eq!(extent(&stats, '#'), None);
    }

    #[test]
    fn t3_2_an_arc_can_pass_outside_its_ends() {
        let program = program("G90 G17 G0 X10 Y0\nG3 X-10 Y0 I-10 J0 F100\n");
        let stats = motion_statistics(&program, 3);
        assert_eq!(extent(&stats, 'Y'), Some(("0".into(), "0".into())));
    }

    #[test]
    fn t3_3_path_lengths() {
        let program = program("G0 X0 Y0 Z0\nG1 X30 Y40 F100\nG2 X50 Y60 R20\nG81 Z-5 R1\n");
        for digits in [0, 3, 18, 40] {
            assert_eq!(
                motion_statistics(&program, digits).path(),
                path_lengths(&program, digits)
            );
        }
    }

    #[test]
    fn t3_4_units_and_feed_modes() {
        let program = program(
            "G0 X0 Y0\nG1 X10 F100\nG20\nX1\nF200\nG95 G1 X2 F0.1\nG0 X0\nG81 Z-1 R1\nG80\nM30\n",
        );
        let stats = motion_statistics(&program, 3);
        // G0 X0 Y0 and G1 X10 in millimetres; X1, G1 X2, G0 X0 and G81 in
        // inches. Rapid lines have no feed mode.
        assert_eq!(modes(&stats), [2, 4, 2, 2]);
        // Every motion line is in one of the units, measured or not.
        let path = stats.path();
        assert_eq!(path.measured() + path.unmeasured(), 6);
        // M-2.2: before a code sets them, the units are the dialect's.
        let first = motion_statistics(&self::program("G0 X1\n"), 3);
        assert_eq!(first.moves_in(Dialect::fanuc_mill().default_units()), 1);
        assert_eq!(modes(&MotionStatistics::new(3)), [0; 4]);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        /// Extents are the least and greatest known end positions of the
        /// walk, the earlier of equal values kept; the path is the path's;
        /// motion lines are counted by the units and feed mode of their state.
        #[test]
        fn extents_follow_the_walk(
            text in "(G9[0145]|G2[01]|G0|G1|G2 R5|G28|G81|G80|X-?[0-9](\\.0)?|Y[0-9]|Z#1|F9|[ \n]){0,40}",
            digits in 0_u8..5,
        ) {
            let program = self::program(&text);
            let stats = motion_statistics(&program, digits);
            for axis in ['X', 'Y', 'Z', 'A'] {
                let mut expected: Option<(Decimal, Decimal)> = None;
                for (_, state) in states(&program) {
                    let Some(at) = state.position(axis) else { continue };
                    expected = Some(match expected {
                        None => (at, at),
                        Some((low, high)) => (
                            if at < low { at } else { low },
                            if at > high { at } else { high },
                        ),
                    });
                }
                let print = |r: Option<(Decimal, Decimal)>| r.map(|(a, b)| (a.to_string(), b.to_string()));
                prop_assert_eq!(extent(&stats, axis), print(expected));
            }
            prop_assert_eq!(stats.path(), path_lengths(&program, digits));
            let mut expected = [0; 4];
            for (_, state) in states(&program).filter(|(_, state)| state.moves()) {
                expected[usize::from(state.units() == Units::Inch)] += 1;
                if state.motion() != Some(Motion::Rapid) {
                    expected[2 + usize::from(state.feed_mode() == FeedMode::PerRevolution)] += 1;
                }
            }
            prop_assert_eq!(modes(&stats), expected);
            prop_assert_eq!(expected[0] + expected[1], stats.path().measured() + stats.path().unmeasured());
        }
    }
}
