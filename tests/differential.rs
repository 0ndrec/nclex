//! Differential test against the nctab reference tokeniser (goal G5).
//!
//! `tests/differential/reference.jsonl` holds the reference's lines, tokens and
//! line facts for the corpus and for generated programs; `generate.py` next to
//! it writes the file, and CI checks that it matches the pinned nctab release.
//!
//! nclex reads the dialect of each record from the nctab profile of that name
//! with the adapter (dialect specification, D-6.4), so that the built-in
//! dialects may know more than nctab's profiles.
#![cfg(feature = "serde")]

use nclex::dialect::Dialect;
use nclex::dialect::nctab::Profile;
use nclex::lex::{DiagnosticCode, LineFacts, Token, TokenKind, Value, tokens};
use nclex::number::Decimal;
use nclex::text::{Encoding, decode, lines};
use serde_json::Value as Json;

/// The dialect of nctab's profile `name`, read with the adapter.
fn profile(name: &str) -> Dialect {
    let path = format!(
        "{}/tests/data/nctab-profiles/{name}.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    toml::from_str::<Profile>(&text).unwrap().into_dialect()
}

/// One reference token: kind, text, address, value.
fn reference_token(json: &Json) -> (String, String, Option<String>, Option<String>) {
    let field = |i: usize| json[i].as_str().map(str::to_owned);
    (field(0).unwrap(), field(1).unwrap(), field(2), field(3))
}

/// Whether an nclex token is the same as a reference token.
fn same(
    token: &Token<'_>,
    (kind, text, address, value): &(String, String, Option<String>, Option<String>),
) -> bool {
    if token.text() != text {
        return false;
    }
    match token.kind() {
        TokenKind::Word {
            address: a,
            value: v,
        } => {
            kind == "word"
                && address.as_deref() == Some(a.encode_utf8(&mut [0; 4]))
                && match (v, value.as_deref()) {
                    (Value::Number(n), Some(written)) => written
                        .parse::<Decimal>()
                        .is_ok_and(|r| (r.mantissa(), r.scale()) == (n.mantissa(), n.scale())),
                    (Value::Expression(e), Some(written)) => e == written,
                    // Deviation L-5.2: the reference has no digit limit.
                    (Value::OutOfRange(digits), Some(written)) => plain(digits) == plain(written),
                    _ => false,
                }
        }
        TokenKind::Space => kind == "space",
        TokenKind::Comment => kind == "comment",
        TokenKind::Skip => kind == "skip",
        TokenKind::Delimiter => kind == "percent",
        TokenKind::Macro => kind == "macro",
        TokenKind::Other => kind == "other",
        _ => false,
    }
}

/// A number as Python's `format(Decimal(text), "f")` writes it: no `+`, no
/// leading zeros.
fn plain(number: &str) -> String {
    let (sign, digits) = match number.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", number.strip_prefix('+').unwrap_or(number)),
    };
    let (integer, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let integer = match integer.trim_start_matches('0') {
        "" => "0",
        trimmed => trimmed,
    };
    if fraction.is_empty() {
        format!("{sign}{integer}")
    } else {
        format!("{sign}{integer}.{fraction}")
    }
}

#[test]
fn nclex_agrees_with_the_reference() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/differential/reference.jsonl"
    );
    let reference = std::fs::read_to_string(path).unwrap();
    let mut checked_lines = 0;
    let mut mismatches = Vec::new();
    for record in reference
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
    {
        let dialect = profile(record["dialect"].as_str().unwrap());
        let text = record["text"].as_str().unwrap();
        let expected = record["lines"].as_array().unwrap();
        let actual: Vec<_> = lines(text).collect();
        if actual.len() != expected.len() {
            mismatches.push(format!(
                "{text:?}: {} lines, reference {}",
                actual.len(),
                expected.len()
            ));
            continue;
        }
        for (line, reference_line) in actual.iter().zip(expected) {
            checked_lines += 1;
            let content = reference_line[0].as_str().unwrap();
            let terminator = reference_line[1].as_str().unwrap();
            let reference_tokens: Vec<_> = reference_line[2]
                .as_array()
                .unwrap()
                .iter()
                .map(reference_token)
                .collect();
            let reference_codes: Vec<_> = reference_line[3]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap())
                .collect();
            let ours: Vec<_> = tokens(line.content(), &dialect).collect();
            // Deviation L-5.2: the reference reports no `number-out-of-range`.
            let codes: Vec<_> = ours
                .iter()
                .filter_map(Token::diagnostic)
                .map(|d| d.code())
                .filter(|&code| code != DiagnosticCode::NumberOutOfRange)
                .map(DiagnosticCode::as_str)
                .collect();
            let facts = LineFacts::of(ours.iter().copied(), &dialect);
            let ours_facts = (
                facts.kind().as_str(),
                facts.block_number().map(|n| n.to_string()),
                facts.is_skipped(),
            );
            let reference_facts = &reference_line[4];
            let reference_facts = (
                reference_facts[0].as_str().unwrap(),
                reference_facts[1].as_str().map(str::to_owned),
                reference_facts[2].as_bool().unwrap(),
            );
            let agrees = (line.content(), line.terminator()) == (content, terminator)
                && ours.len() == reference_tokens.len()
                && ours.iter().zip(&reference_tokens).all(|(t, r)| same(t, r))
                && codes == reference_codes
                && ours_facts == reference_facts;
            if !agrees {
                mismatches.push(format!(
                    "{} {content:?}\n  nclex:     {ours:?} {codes:?} {ours_facts:?}\n  reference: {reference_tokens:?} {reference_codes:?} {reference_facts:?}",
                    dialect.name()
                ));
            }
        }
    }
    assert!(checked_lines > 3000, "only {checked_lines} reference lines");
    assert!(
        mismatches.is_empty(),
        "{} of {checked_lines} lines differ from the reference; first ones:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// `text::decode` decodes as the reference's `decode_bytes` does (R-1).
#[test]
fn decoding_agrees_with_the_reference() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/differential/decoding.jsonl"
    );
    let reference = std::fs::read_to_string(path).unwrap();
    let mut checked = 0;
    for record in reference
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
    {
        let hex = record["bytes"].as_str().unwrap();
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let decoded = decode(&bytes);
        let encoding = match decoded.encoding() {
            Encoding::Utf8 => "utf8",
            Encoding::Cp1251 => "cp1251",
            Encoding::Latin1 => "latin1",
            other => panic!("{other:?}"),
        };
        assert_eq!(
            (decoded.text(), encoding, decoded.had_bom()),
            (
                record["text"].as_str().unwrap(),
                record["encoding"].as_str().unwrap(),
                record["bom"].as_bool().unwrap()
            ),
            "bytes {hex}"
        );
        checked += 1;
    }
    assert!(checked > 250, "only {checked} decodings");
}

/// A reference query as an nclex query.
fn query_of(json: &Json) -> nclex::query::Query {
    use nclex::query::Query;
    let number = |v: &Json| v.as_str().unwrap().parse::<Decimal>().unwrap();
    match json["kind"].as_str().unwrap() {
        "text" => Query::text(json["literal"].as_str().unwrap())
            .case_sensitive(json["case_sensitive"].as_bool().unwrap())
            .in_comments(json["in_comments"].as_bool().unwrap()),
        "code" => Query::code(json["code"].as_str().unwrap()).unwrap(),
        "word" => {
            let address = json["address"].as_str().unwrap().chars().next().unwrap();
            let mut query = Query::word(address);
            for value in json["values"].as_array().unwrap() {
                query = query.value(number(value));
            }
            if let Some(min) = json.get("min") {
                query = query.min(number(min));
            }
            if let Some(max) = json.get("max") {
                query = query.max(number(max));
            }
            query
        }
        other => panic!("{other}"),
    }
}

/// Queries, tool changes, motion-mode lines and blocks agree with the
/// reference's search and editor navigation (query specification).
#[test]
fn queries_agree_with_the_reference() {
    use nclex::program::Program;
    use nclex::query::{block, motion_mode_lines, tool_changes};

    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/differential/queries.jsonl"
    );
    let reference = std::fs::read_to_string(path).unwrap();
    let (mut programs, mut matches) = (0, 0);
    for record in reference
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
    {
        let dialect = profile(record["dialect"].as_str().unwrap());
        let text = record["text"].as_str().unwrap();
        let program = Program::new(text, dialect).unwrap();
        let within = |what: &str| format!("{what} in {text:?}");

        for query in record["queries"].as_array().unwrap() {
            // The reference counts columns in characters.
            let ours: Vec<_> = query_of(query)
                .find(program.lines())
                .map(|m| {
                    let content = m.line().content();
                    let column = content[..m.span().start].chars().count();
                    (
                        m.line().index(),
                        column,
                        m.text().chars().count(),
                        m.text().to_owned(),
                        m.block_number(),
                    )
                })
                .collect();
            let expected: Vec<_> = query["matches"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| {
                    (
                        usize::try_from(m[0].as_u64().unwrap()).unwrap(),
                        usize::try_from(m[1].as_u64().unwrap()).unwrap(),
                        usize::try_from(m[2].as_u64().unwrap()).unwrap(),
                        m[3].as_str().unwrap().to_owned(),
                        m[4].as_i64(),
                    )
                })
                .collect();
            assert_eq!(ours, expected, "{}", within(&query.to_string()));
            matches += ours.len();
        }

        let address = record["tool_address"]
            .as_str()
            .unwrap()
            .chars()
            .next()
            .unwrap();
        let tools: Vec<_> = tool_changes(program.lines(), address)
            .map(|c| (c.line().index(), c.tool()))
            .collect();
        let expected: Vec<_> = record["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    usize::try_from(t[0].as_u64().unwrap()).unwrap(),
                    t[1].as_i64(),
                )
            })
            .collect();
        assert_eq!(tools, expected, "{}", within("tool changes"));

        let modes: Vec<_> = motion_mode_lines(program.lines())
            .map(|l| l.index())
            .collect();
        let expected: Vec<_> = record["modes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| usize::try_from(m.as_u64().unwrap()).unwrap())
            .collect();
        assert_eq!(modes, expected, "{}", within("motion modes"));

        for pair in record["blocks"].as_array().unwrap() {
            let number = pair[0].as_i64().unwrap();
            let line = block(program.lines(), number).map(|l| l.index());
            let expected = pair[1].as_u64().map(|i| usize::try_from(i).unwrap());
            assert_eq!(line, expected, "{}", within(&format!("block {number}")));
        }
        programs += 1;
    }
    assert!(programs > 450, "only {programs} programs");
    assert!(matches > 700, "only {matches} matches");
}

/// A reference decimal, written as nclex writes the same value; one with
/// more digits than nclex holds is unknown in nclex (M-5.1).
#[cfg(feature = "state")]
fn canonical(json: &Json) -> Json {
    use serde_json::json;

    json.as_str()
        .and_then(|text| text.parse::<Decimal>().ok())
        .map_or(Json::Null, |value| json!(value.to_string()))
}

/// A reference tool or offset number; one with more digits than a decimal
/// holds is unknown in nclex (M-5.1).
#[cfg(feature = "state")]
fn integer(json: &Json) -> Json {
    use serde_json::json;

    json.as_i64()
        .filter(|n| n.unsigned_abs() < 1_000_000_000_000_000_000)
        .map_or(Json::Null, |n| json!(n))
}

/// Units in the reference's form.
#[cfg(feature = "state")]
const fn units_name(units: nclex::modal::Units) -> &'static str {
    match units {
        nclex::modal::Units::Millimetre => "mm",
        nclex::modal::Units::Inch => "inch",
    }
}

/// An nclex state in the reference's form.
#[cfg(feature = "state")]
fn ours(state: &nclex::state::State, dialect: &Dialect) -> Json {
    use nclex::modal::{Compensation, Distance, FeedMode, Motion, Plane, Spindle};
    use serde_json::json;

    let decimal = |value: Option<Decimal>| value.map(|v| v.to_string());
    let motion = state.motion().map(|motion| match motion {
        Motion::Rapid => 0,
        Motion::Linear => 1,
        Motion::ArcClockwise => 2,
        Motion::ArcCounterClockwise => 3,
        Motion::Cycle(code) => code,
        // A motion mode added later has no reference code yet.
        _ => u16::MAX,
    });
    let positions: serde_json::Map<_, _> = dialect
        .axes()
        .filter(|&axis| state.start(axis).is_some() || state.position(axis).is_some())
        .map(|axis| {
            let pair = json!([decimal(state.start(axis)), decimal(state.position(axis))]);
            (axis.to_string(), pair)
        })
        .collect();
    json!([
        motion,
        match state.plane() {
            Plane::XY => "XY",
            Plane::ZX => "ZX",
            Plane::YZ => "YZ",
        },
        state.distance() == Distance::Absolute,
        match state.compensation() {
            Compensation::Off => 40,
            Compensation::Left => 41,
            Compensation::Right => 42,
        },
        units_name(state.units()),
        match state.feed_mode() {
            FeedMode::PerMinute => 94,
            FeedMode::PerRevolution => 95,
            other => panic!("nctab has no feed mode {other:?}"),
        },
        state.tool(),
        state.radius_offset(),
        state.length_offset(),
        decimal(state.feed()),
        decimal(state.speed()),
        match state.spindle() {
            Spindle::Clockwise => "cw",
            Spindle::CounterClockwise => "ccw",
            Spindle::Stopped => "off",
            other => panic!("nctab has no spindle state {other:?}"),
        },
        state.coolant(),
        state.moves(),
        positions,
    ])
}

/// Whether the value of the last word with `address` in `line` is an
/// expression, if the state reads such a word there (M-2.4, M-2.5).
#[cfg(feature = "state")]
fn last_is_expression(line: nclex::program::Line<'_>, address: Option<char>) -> Option<bool> {
    use nclex::lex::LineKind;

    if matches!(
        line.facts().kind(),
        LineKind::Blank | LineKind::Comment | LineKind::Header
    ) {
        return None;
    }
    line.tokens()
        .filter_map(|token| match token.kind() {
            TokenKind::Word { address: a, value } if Some(a) == address => {
                Some(matches!(value, Value::Expression(_)))
            }
            _ => None,
        })
        .last()
}

/// For each line of `program`, the axes that are unknown at its start or its
/// end because an earlier line, or this one, names them beside a `G` code the
/// dialect does not know (C-31, M-2.6), until nclex knows them again. nctab
/// takes such words as a move. Checks that nclex does not know them on the
/// line itself.
#[cfg(feature = "state")]
fn unclear_axes(program: &nclex::program::Program) -> Vec<std::collections::BTreeSet<char>> {
    use nclex::lex::LineKind;
    use nclex::modal::Effect;

    let dialect = program.dialect();
    let mut lost = std::collections::BTreeSet::new();
    nclex::state::states(program)
        .map(|(line, state)| {
            let before = lost.clone();
            let kind = line.facts().kind();
            let read = !matches!(kind, LineKind::Blank | LineKind::Comment | LineKind::Header);
            let codes = || {
                line.tokens().filter_map(|token| match token.kind() {
                    TokenKind::Word {
                        address: address @ ('G' | 'M'),
                        value: Value::Number(code),
                    } => Some((address, dialect.code(address, code))),
                    _ => None,
                })
            };
            let unknown = dialect.has_complete_table('G')
                && codes().any(|(address, code)| address == 'G' && code.is_none());
            let taken = codes()
                .filter_map(|(_, code)| code)
                .flat_map(nclex::dialect::Code::effects)
                .any(|effect| {
                    matches!(
                        effect,
                        Effect::Motion(_)
                            | Effect::ReferenceReturn
                            | Effect::NoMove
                            | Effect::Call
                            | Effect::SetPosition
                    )
                });
            if read && unknown && !taken {
                for token in line.tokens() {
                    if let TokenKind::Word { address, .. } = token.kind() {
                        if dialect.is_axis(address) {
                            assert_eq!(state.position(address), None, "{:?}", line.content());
                            lost.insert(address);
                        }
                    }
                }
            }
            lost.retain(|&axis| state.position(axis).is_none());
            before.union(&lost).copied().collect()
        })
        .collect()
}

/// The modal state of every line agrees with the reference's state walk (state
/// specification, sections 2 and 3).
#[cfg(feature = "state")]
#[test]
fn states_agree_with_the_reference() {
    use nclex::dialect::WordRole;
    use nclex::program::Program;
    use nclex::state::states;
    use serde_json::json;

    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/differential/states.jsonl"
    );
    let reference = std::fs::read_to_string(path).unwrap();
    let (mut programs, mut moves) = (0, 0);
    // Lines whose feed or speed the reference keeps past an expression (C-27).
    let mut kept = [0, 0];
    // Positions beside or after an unknown code that nclex leaves unknown (C-31).
    let mut unclear = 0;
    for record in reference
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
    {
        let dialect = profile(record["dialect"].as_str().unwrap());
        let text = record["text"].as_str().unwrap();
        let program = Program::new(text, dialect.clone()).unwrap();
        let expected = record["states"].as_array().unwrap();
        let walked: Vec<_> = states(&program).collect();
        assert_eq!(walked.len(), expected.len(), "lines of {text:?}");
        let addresses = [WordRole::Feed, WordRole::Speed].map(|role| dialect.address(role));
        let mut by_expression = [false, false];
        let lost = unclear_axes(&program);
        for (((line, state), reference), lost) in walked.iter().zip(expected).zip(&lost) {
            let mut reference = reference.clone();
            for i in [6, 7, 8] {
                reference[i] = integer(&reference[i]);
            }
            for (n, i) in [9, 10].into_iter().enumerate() {
                reference[i] = canonical(&reference[i]);
                // C-27 (M-5.7): a feed or speed word with an expression leaves
                // nctab's value, and makes nclex's unknown.
                if let Some(expression) = last_is_expression(*line, addresses[n]) {
                    by_expression[n] = expression;
                }
                if by_expression[n] && !reference[i].is_null() {
                    reference[i] = Json::Null;
                    kept[n] += 1;
                }
            }
            // C-19 (M-5.6): where nctab's units are unknown, nclex's are the
            // dialect's default units.
            if reference[4].is_null() {
                reference[4] = json!(units_name(dialect.default_units()));
            }
            if let Some(positions) = reference[14].as_object_mut() {
                for (axis, pair) in positions.iter_mut() {
                    *pair = json!([canonical(&pair[0]), canonical(&pair[1])]);
                    // C-31 (M-2.6): nctab moves these axes.
                    let axis = axis.chars().next().unwrap();
                    if lost.contains(&axis) {
                        for (i, ours) in [state.start(axis), state.position(axis)]
                            .into_iter()
                            .enumerate()
                        {
                            if ours.is_none() && !pair[i].is_null() {
                                pair[i] = Json::Null;
                                unclear += 1;
                            }
                        }
                    }
                }
                positions.retain(|_, pair| pair != &json!([null, null]));
            }
            assert_eq!(
                ours(state, &dialect),
                reference,
                "line {} {:?} of {text:?}",
                line.index(),
                line.content()
            );
            moves += usize::from(state.moves());
        }
        programs += 1;
    }
    assert!(programs > 700, "{programs} programs");
    assert!(moves > 2000, "{moves} motion lines");
    assert!(
        kept.iter().all(|&n| n > 50),
        "{kept:?} kept past an expression"
    );
    assert!(unclear > 50, "{unclear} positions after an unknown code");
}

/// Path lengths (state specification, section 4) against nctab's `PathMeter`:
/// every motion line, measured or not, and the totals.
/// `dialect` with an arc tolerance of 0 in both unit systems, as nctab has
/// none (C-15).
#[cfg(feature = "state")]
fn without_arc_tolerance(dialect: Dialect) -> Dialect {
    use nclex::modal::Units;

    let zero = Decimal::new(0, 0).unwrap();
    dialect
        .with_arc_tolerance(Units::Millimetre, zero)
        .and_then(|d| d.with_arc_tolerance(Units::Inch, zero))
        .unwrap()
}

#[cfg(feature = "state")]
#[test]
fn paths_agree_with_the_reference() {
    use nclex::path::{Measure, Reason, path_lengths, segments};
    use nclex::program::Program;
    use serde_json::json;

    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/differential/paths.jsonl"
    );
    let reference = std::fs::read_to_string(path).unwrap();
    let (mut programs, mut arcs, mut other_axes) = (0, 0, 0);
    for record in reference
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
    {
        // nctab has no arc tolerance (C-15).
        let dialect = without_arc_tolerance(profile(record["dialect"].as_str().unwrap()));
        let text = record["text"].as_str().unwrap();
        let digits = u8::try_from(record["digits"].as_u64().unwrap()).unwrap();
        let program = Program::new(text, dialect).unwrap();
        let expected = record["lines"].as_array().unwrap();
        let measured: Vec<_> = segments(&program, digits).collect();
        assert_eq!(measured.len(), expected.len(), "motion lines of {text:?}");
        // A line with a number over 18 digits is not measured: as an axis value
        // the position is unknown (C-9), on an arc it is out of range (C-14).
        // The totals of such a program cannot agree. Nor can those of a
        // program that moves an axis other than X, Y and Z, which nctab
        // measures by X, Y and Z alone (C-25).
        let mut totals_differ = false;
        for ((line, measure), reference) in measured.iter().zip(expected) {
            if *measure == Measure::Unmeasured(Reason::Axis) {
                totals_differ = true;
                other_axes += 1;
                continue;
            }
            let ours = match measure {
                Measure::Rapid(length) => json!([line.index(), "rapid", length.to_string()]),
                Measure::Linear(length) => json!([line.index(), "linear", length.to_string()]),
                Measure::Arc(length) => json!([line.index(), "arc", length.to_string()]),
                Measure::Unmeasured(_) => json!([line.index(), null, null]),
                other => panic!("nctab has no measure {other:?}"),
            };
            let too_long = line.tokens().any(|token| {
                matches!(
                    token.kind(),
                    TokenKind::Word {
                        value: Value::OutOfRange(_),
                        ..
                    }
                )
            });
            if matches!(measure, Measure::Unmeasured(_)) && too_long {
                totals_differ = true;
                continue;
            }
            let mut reference = reference.clone();
            reference[2] = normal(&reference[2]);
            assert_eq!(
                normal_measure(&ours),
                reference,
                "line {} {:?} of {text:?}, {digits} digits",
                line.index(),
                line.content()
            );
            arcs += usize::from(matches!(measure, Measure::Arc(_)));
        }
        let totals = &record["totals"];
        let path = path_lengths(&program, digits);
        if !totals_differ {
            assert_eq!(
                json!([
                    normal(&json!(path.rapid().to_string())),
                    normal(&json!(path.linear().to_string())),
                    normal(&json!(path.arc().to_string())),
                    path.measured(),
                    path.unmeasured()
                ]),
                json!([
                    normal(&totals[0]),
                    normal(&totals[1]),
                    normal(&totals[2]),
                    totals[3],
                    totals[4]
                ]),
                "totals of {text:?}, {digits} digits"
            );
        }
        programs += 1;
    }
    assert!(programs > 1000, "{programs} programs");
    assert!(arcs > 1500, "{arcs} arcs measured");
    assert!(other_axes > 0, "{other_axes} lines move another axis");
}

/// A measure as the reference writes it, with the length as a canonical number.
#[cfg(feature = "state")]
fn normal_measure(measure: &Json) -> Json {
    let mut measure = measure.clone();
    measure[2] = normal(&measure[2]);
    measure
}

/// A reference decimal by value: without trailing fraction zeros.
#[cfg(feature = "state")]
fn normal(json: &Json) -> Json {
    use serde_json::json;

    json.as_str().map_or(Json::Null, |text| {
        let text = if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.')
        } else {
            text
        };
        json!(text)
    })
}

/// Lint (lint specification) against nctab's check: every diagnostic of every
/// program, in order, with the fields of N-2.6.
#[cfg(feature = "lint")]
#[test]
fn lints_agree_with_the_reference() {
    use nclex::dialect::WordRole;
    use nclex::lint::lint;
    use nclex::program::Program;

    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/differential/lints.jsonl"
    );
    let reference = std::fs::read_to_string(path).unwrap();
    let (mut programs, mut diagnostics, mut known) = (0, 0, 0);
    let mut in_effect = 0;
    for record in reference
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
    {
        // nctab has no arc tolerance (N-6.3), and one radius tolerance,
        // 0.001, whatever the units (C-20).
        let nctab = Decimal::new(1, 3).unwrap();
        let dialect = without_arc_tolerance(profile(record["dialect"].as_str().unwrap()))
            .with_radius_tolerance(nclex::modal::Units::Millimetre, nctab)
            .and_then(|d| d.with_radius_tolerance(nclex::modal::Units::Inch, nctab))
            .unwrap();
        let text = record["text"].as_str().unwrap();
        let program = Program::new(text, dialect).unwrap();
        // nctab has no bound on numbers (C-4), nor the rules of N-7.
        let ours: Vec<Json> = lint(&program)
            .diagnostics()
            .iter()
            .filter(|d| {
                ![
                    "number-out-of-range",
                    "modal-group-conflict",
                    "axis-words-conflict",
                    "arc-zero-radius",
                    "too-many-m-codes",
                    "number-without-point",
                ]
                .contains(&d.code())
            })
            .map(|d| {
                let mut json = serde_json::to_value(d.in_program(&program)).unwrap();
                // nctab's message names no tolerance (C-21).
                if d.code() == "arc-radius-mismatch" {
                    let message = d.message().strip_suffix(", more than the tolerance 0.001");
                    json["message"] = Json::from(message.unwrap());
                }
                json
            })
            .collect();
        // A code with an effect is known (N-6.9), where nctab's dictionary may
        // leave it out.
        let expected: Vec<Json> = record["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| {
                let by_effect = d["code"] == "unknown-code" && {
                    let message = d["message"].as_str().unwrap();
                    let word = message.split(' ').next().unwrap();
                    let address = word.chars().next().unwrap().to_ascii_uppercase();
                    let value: Decimal = word[1..].parse().unwrap();
                    program
                        .dialect()
                        .code(address, value)
                        .is_some_and(|code| !code.effects().is_empty())
                };
                known += usize::from(by_effect);
                // C-28 (N-6.12): a feed word with an expression is in effect.
                let by_expression = d["code"] == "feed-missing" && {
                    // Counted from 1.
                    let line = usize::try_from(d["line"].as_u64().unwrap()).unwrap();
                    let feed = program.dialect().address(WordRole::Feed);
                    program
                        .lines()
                        .take(line)
                        .any(|line| last_is_expression(line, feed) == Some(true))
                };
                in_effect += usize::from(by_expression);
                !by_effect && !by_expression
            })
            .cloned()
            .collect();
        assert_eq!(ours, expected, "{} {text:?}", record["dialect"]);
        programs += 1;
        diagnostics += ours.len();
    }
    assert!(programs > 600, "{programs} programs");
    assert!(diagnostics > 4000, "{diagnostics} diagnostics");
    assert!(known < 300, "{known} codes known by their effect");
    assert!(in_effect > 0, "{in_effect} feeds given by an expression");
}
