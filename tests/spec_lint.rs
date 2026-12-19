//! Lint specification, sections 2 and 3: the walk, order, selection and
//! summary (N-2.2 to N-2.5), categories (N-2.8), and the rules of lines and
//! blocks (N-3).
#![cfg(feature = "lint")]

use std::cell::RefCell;
use std::rc::Rc;

use nclex::dialect::Dialect;
use nclex::lint::{
    ArcProblems, AxisWordsConflict, Category, ClampedAxisMoves, CompWithoutOffset, Context,
    CuttingWithoutSpindle, CycleWithoutCancel, Diagnostic, DuplicateAddress, FeedMissing,
    ImpliedPoint, IncrementalNotRestored, LengthCompWithoutOffset, Lint, MissingDelimiter,
    MissingProgramEnd, ModalGroupConflict, ParseIssues, Rule, Severity, SpeedWithoutSpindle,
    TooManyMCodes, ToolNotChanged, UnknownCode, ZeroRadiusArc, lint,
};
use nclex::program::{Line, Program};
use nclex::state::State;

fn program(source: &str) -> Program {
    Program::new(source, Dialect::fanuc_mill()).unwrap()
}

/// `(line, severity, code, message)` of every diagnostic.
/// What a rule's run gives: `(line, severity, code, message)` by value.
type Found = Vec<(Option<usize>, Severity, String, String)>;

fn found(diagnostics: &[Diagnostic]) -> Vec<(Option<usize>, Severity, &str, &str)> {
    diagnostics
        .iter()
        .map(|d| (d.line(), d.severity(), d.code(), d.message()))
        .collect()
}

fn run(rule: impl Rule + 'static, source: &str) -> Found {
    let summary = Lint::empty().with_rule(rule).run(&program(source));
    summary
        .diagnostics()
        .iter()
        .map(|d| {
            (
                d.line(),
                d.severity(),
                d.code().to_owned(),
                d.message().to_owned(),
            )
        })
        .collect()
}

fn messages(rule: impl Rule + 'static, source: &str) -> Vec<String> {
    run(rule, source).into_iter().map(|(.., m)| m).collect()
}

// --------------------------------------------------------------------- N-2.2

/// A rule that writes down what it is shown, and is done after `stop` lines.
struct Recorder {
    seen: Rc<RefCell<Vec<String>>>,
    stop: Option<usize>,
    lines: usize,
}

impl Recorder {
    fn new(stop: Option<usize>) -> (Self, Rc<RefCell<Vec<String>>>) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let rule = Self {
            seen: Rc::clone(&seen),
            stop,
            lines: 0,
        };
        (rule, seen)
    }
}

impl Rule for Recorder {
    fn codes(&self) -> &'static [&'static str] {
        &["recorded"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, _: &mut Context<'_>, line: Line<'_>, state: &State) {
        self.lines += 1;
        self.seen
            .borrow_mut()
            .push(format!("{} {:?}", line.index(), state.distance()));
    }

    fn end(&mut self, _: &mut Context<'_>, last: Line<'_>, state: &State) {
        self.seen
            .borrow_mut()
            .push(format!("end {} {:?}", last.index(), state.distance()));
    }

    fn done(&self) -> bool {
        self.stop.is_some_and(|stop| self.lines >= stop)
    }
}

fn recorded(rule: Recorder, seen: &Rc<RefCell<Vec<String>>>, source: &str) -> Vec<String> {
    let _ = Lint::empty().with_rule(rule).run(&program(source));
    seen.borrow().clone()
}

#[test]
fn n2_2_every_line_in_order_with_its_state_then_the_end() {
    let (rule, seen) = Recorder::new(None);
    assert_eq!(
        recorded(rule, &seen, "G0 X1\nG91\nG0 X1\n"),
        [
            "0 Absolute",
            "1 Incremental",
            "2 Incremental",
            "end 2 Incremental"
        ]
    );
}

#[test]
fn n2_2_an_empty_program_has_one_empty_line_and_its_end() {
    // A program has at least one line (P-2.1).
    let (rule, seen) = Recorder::new(None);
    assert_eq!(recorded(rule, &seen, ""), ["0 Absolute", "end 0 Absolute"]);
}

#[test]
fn n2_2_a_rule_that_has_seen_enough_still_gets_the_end() {
    let (rule, seen) = Recorder::new(Some(2));
    assert_eq!(
        recorded(rule, &seen, "G0 X1\nG91\nG90\nG0 X2\n"),
        ["0 Absolute", "1 Incremental", "end 3 Absolute"]
    );
    let (rule, seen) = Recorder::new(Some(0));
    assert_eq!(recorded(rule, &seen, "G0 X1\nG91\n"), ["end 1 Incremental"]);
}

#[test]
fn n2_2_the_state_is_that_of_the_walk() {
    let (rule, seen) = Recorder::new(None);
    let lines = recorded(rule, &seen, "G91\n\n(comment)\n");
    assert_eq!(
        lines,
        [
            "0 Incremental",
            "1 Incremental",
            "2 Incremental",
            "end 2 Incremental"
        ]
    );
}

// --------------------------------------------------------------------- N-2.3

/// A rule that reports a fixed list of findings at the end.
struct Fixed {
    codes: &'static [&'static str],
    found: Vec<(Option<usize>, Severity, &'static str, &'static str)>,
    at_line: Option<usize>,
}

impl Rule for Fixed {
    fn codes(&self) -> &'static [&'static str] {
        self.codes
    }

    fn category(&self) -> Category {
        Category::Structure
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        if self.at_line == Some(line.index()) {
            for &(at, severity, code, message) in &self.found {
                cx.report(at, severity, code, message);
            }
        }
    }

    fn end(&mut self, cx: &mut Context<'_>, _: Line<'_>, _: &State) {
        if self.at_line.is_none() {
            for &(at, severity, code, message) in &self.found {
                cx.report(at, severity, code, message);
            }
        }
    }
}

#[test]
fn n2_3_by_line_whole_program_first_then_severity_then_code() {
    let rule = Fixed {
        codes: &["a", "b", "c"],
        found: vec![
            (Some(2), Severity::Info, "a", "1"),
            (Some(1), Severity::Info, "a", "2"),
            (Some(1), Severity::Warning, "b", "3"),
            (Some(1), Severity::Error, "c", "4"),
            (None, Severity::Info, "c", "5"),
            (Some(1), Severity::Warning, "a", "6"),
            (Some(0), Severity::Error, "b", "7"),
            (None, Severity::Error, "a", "8"),
        ],
        at_line: None,
    };
    let summary = Lint::empty().with_rule(rule).run(&program("A\nB\nC\n"));
    let order: Vec<_> = summary
        .diagnostics()
        .iter()
        .map(Diagnostic::message)
        .collect();
    assert_eq!(order, ["8", "5", "7", "4", "6", "3", "2", "1"]);
}

#[test]
fn n2_3_codes_compare_as_bytes() {
    let rule = Fixed {
        codes: &["b", "B", "a-b", "a"],
        found: vec![
            (Some(0), Severity::Warning, "b", "b"),
            (Some(0), Severity::Warning, "a-b", "a-b"),
            (Some(0), Severity::Warning, "B", "B"),
            (Some(0), Severity::Warning, "a", "a"),
        ],
        at_line: None,
    };
    let summary = Lint::empty().with_rule(rule).run(&program("A\n"));
    let order: Vec<_> = summary.diagnostics().iter().map(Diagnostic::code).collect();
    assert_eq!(order, ["B", "a", "a-b", "b"]);
}

#[test]
fn n2_3_equal_diagnostics_keep_the_order_of_reporting() {
    let rule = Fixed {
        codes: &["same"],
        found: vec![
            (Some(0), Severity::Info, "same", "first"),
            (Some(0), Severity::Info, "same", "second"),
            (Some(0), Severity::Info, "same", "third"),
        ],
        at_line: None,
    };
    let summary = Lint::empty().with_rule(rule).run(&program("A\n"));
    let order: Vec<_> = summary
        .diagnostics()
        .iter()
        .map(Diagnostic::message)
        .collect();
    assert_eq!(order, ["first", "second", "third"]);
}

#[test]
fn n2_3_equal_diagnostics_of_two_rules_keep_the_order_of_the_rules() {
    // The first rule reports at the end, the second while walking: the first
    // rule's diagnostic still comes first.
    let at_end = Fixed {
        codes: &["same"],
        found: vec![(Some(0), Severity::Info, "same", "first rule")],
        at_line: None,
    };
    let walking = Fixed {
        codes: &["same"],
        found: vec![(Some(0), Severity::Info, "same", "second rule")],
        at_line: Some(0),
    };
    let summary = Lint::empty()
        .with_rule(at_end)
        .with_rule(walking)
        .run(&program("A\n"));
    let order: Vec<_> = summary
        .diagnostics()
        .iter()
        .map(Diagnostic::message)
        .collect();
    assert_eq!(order, ["first rule", "second rule"]);
}

// --------------------------------------------------------------------- N-2.4

const ALL: &str = "G0 X1 X2 @\nG77\n";

#[test]
fn n2_4_every_built_in_rule_runs_by_default() {
    let summary = lint(&program(ALL));
    let codes: Vec<_> = summary.diagnostics().iter().map(Diagnostic::code).collect();
    assert_eq!(
        codes,
        [
            "missing-delimiter",
            "missing-program-end",
            "duplicate-address",
            "unexpected-char",
            "unknown-code"
        ]
    );
    assert_eq!(Lint::new().run(&program(ALL)), summary);
    assert_eq!(Lint::default().run(&program(ALL)), summary);
}

#[test]
fn n2_4_the_built_in_codes() {
    let codes: Vec<_> = Lint::new().codes().collect();
    assert_eq!(
        codes,
        [
            "unclosed-comment",
            "word-no-value",
            "bad-macro",
            "unexpected-char",
            "number-out-of-range",
            "duplicate-address",
            "unknown-code",
            "comp-without-offset",
            "length-comp-without-offset",
            "cutting-without-spindle",
            "speed-without-spindle",
            "incremental-not-restored",
            "feed-missing",
            "tool-not-changed",
            "missing-program-end",
            "missing-delimiter",
            "arc-r-and-ijk",
            "arc-no-center",
            "arc-r-full-circle",
            "arc-r-too-small",
            "arc-radius-mismatch",
            "cycle-without-cancel",
            "modal-group-conflict",
            "axis-words-conflict",
            "arc-zero-radius",
            "too-many-m-codes",
            "number-without-point",
            "clamped-axis-moves",
        ]
    );
    assert_eq!(Lint::empty().codes().count(), 0);
}

#[test]
fn n2_4_only_the_chosen_codes_are_reported() {
    let summary = Lint::new()
        .only(["unknown-code", "unexpected-char"])
        .run(&program(ALL));
    let codes: Vec<_> = summary.diagnostics().iter().map(Diagnostic::code).collect();
    assert_eq!(codes, ["unexpected-char", "unknown-code"]);
    // A later choice replaces an earlier one.
    let summary = Lint::new()
        .only(["unknown-code"])
        .only([String::from("duplicate-address")])
        .run(&program(ALL));
    let codes: Vec<_> = summary.diagnostics().iter().map(Diagnostic::code).collect();
    assert_eq!(codes, ["duplicate-address"]);
    // Nothing chosen, nothing reported.
    let none: [&str; 0] = [];
    let nothing: &[Diagnostic] = &[];
    assert_eq!(
        Lint::new().only(none).run(&program(ALL)).diagnostics(),
        nothing
    );
}

#[test]
fn n2_4_a_rule_none_of_whose_codes_is_chosen_does_not_run() {
    let (rule, seen) = Recorder::new(None);
    let _ = Lint::empty()
        .with_rule(rule)
        .only(["other"])
        .run(&program("G0 X1\n"));
    assert_eq!(*seen.borrow(), Vec::<String>::new());
    let (rule, seen) = Recorder::new(None);
    let _ = Lint::empty()
        .with_rule(rule)
        .only(["recorded"])
        .run(&program("G0 X1\n"));
    assert_eq!(seen.borrow().len(), 2);
}

#[test]
fn n2_4_a_rule_with_several_codes_reports_only_the_chosen_ones() {
    let rule = Fixed {
        codes: &["one", "two"],
        found: vec![
            (Some(0), Severity::Error, "one", "one"),
            (Some(0), Severity::Error, "two", "two"),
        ],
        at_line: Some(0),
    };
    let summary = Lint::empty()
        .with_rule(rule)
        .only(["two"])
        .run(&program("A\n"));
    assert_eq!(
        found(summary.diagnostics()),
        [(Some(0), Severity::Error, "two", "two")]
    );
}

#[test]
fn n2_4_a_rule_asks_what_is_wanted() {
    struct Asks(Rc<RefCell<Vec<bool>>>);
    impl Rule for Asks {
        fn codes(&self) -> &'static [&'static str] {
            &["one", "two"]
        }
        fn category(&self) -> Category {
            Category::Structure
        }
        fn line(&mut self, cx: &mut Context<'_>, _: Line<'_>, _: &State) {
            self.0
                .borrow_mut()
                .extend([cx.wants("one"), cx.wants("two"), cx.wants("three")]);
        }
    }
    let asked = Rc::new(RefCell::new(Vec::new()));
    let _ = Lint::empty()
        .with_rule(Asks(Rc::clone(&asked)))
        .run(&program("A\n"));
    assert_eq!(*asked.borrow(), [true, true, true]);
    asked.borrow_mut().clear();
    let _ = Lint::empty()
        .with_rule(Asks(Rc::clone(&asked)))
        .only(["two"])
        .run(&program("A\n"));
    assert_eq!(*asked.borrow(), [false, true, false]);
}

/// The codes of the diagnostics of `lint` on [`ALL`].
fn codes_of(lint: Lint) -> Vec<String> {
    lint.run(&program(ALL))
        .diagnostics()
        .iter()
        .map(|d| d.code().to_owned())
        .collect()
}

#[test]
fn n2_4_only_the_chosen_categories_are_reported() {
    assert_eq!(
        codes_of(Lint::new().only_in([Category::Syntax])),
        ["unexpected-char"]
    );
    assert_eq!(
        codes_of(Lint::new().only_in([Category::Structure])),
        [
            "missing-delimiter",
            "missing-program-end",
            "duplicate-address",
            "unknown-code"
        ]
    );
    assert_eq!(
        codes_of(Lint::new().only_in([Category::Syntax, Category::Modal])),
        ["unexpected-char"]
    );
    // A later choice replaces an earlier one.
    assert_eq!(
        codes_of(
            Lint::new()
                .only_in([Category::Modal])
                .only_in([Category::Syntax])
        ),
        ["unexpected-char"]
    );
    // Nothing chosen, nothing reported.
    assert_eq!(codes_of(Lint::new().only_in([])), Vec::<String>::new());
}

#[test]
fn n2_4_a_rule_whose_category_is_not_chosen_does_not_run() {
    // The recorder is a modal rule.
    let (rule, seen) = Recorder::new(None);
    let _ = Lint::empty()
        .with_rule(rule)
        .only_in([Category::Syntax, Category::Structure])
        .run(&program("G0 X1\n"));
    assert_eq!(*seen.borrow(), Vec::<String>::new());
    let (rule, seen) = Recorder::new(None);
    let _ = Lint::empty()
        .with_rule(rule)
        .only_in([Category::Modal])
        .run(&program("G0 X1\n"));
    assert_eq!(seen.borrow().len(), 2);
}

#[test]
fn n2_4_codes_and_categories_both_chosen() {
    assert_eq!(
        codes_of(
            Lint::new()
                .only(["unknown-code", "unexpected-char"])
                .only_in([Category::Structure])
        ),
        ["unknown-code"]
    );
    assert_eq!(
        codes_of(
            Lint::new()
                .only_in([Category::Structure])
                .only(["unknown-code", "unexpected-char"])
        ),
        ["unknown-code"]
    );
    assert_eq!(
        codes_of(
            Lint::new()
                .only(["unexpected-char"])
                .only_in([Category::Modal])
        ),
        Vec::<String>::new()
    );
}

// --------------------------------------------------------------------- N-2.5

#[test]
fn n2_5_counts_and_clean() {
    let rule = Fixed {
        codes: &["e", "w", "i"],
        found: vec![
            (Some(0), Severity::Warning, "w", ""),
            (None, Severity::Info, "i", ""),
            (Some(0), Severity::Error, "e", ""),
            (Some(0), Severity::Warning, "w", ""),
        ],
        at_line: Some(0),
    };
    let summary = Lint::empty().with_rule(rule).run(&program("A\n"));
    assert_eq!(
        (summary.errors(), summary.warnings(), summary.infos()),
        (1, 2, 1)
    );
    assert!(!summary.is_clean());

    // With the two whole-program warnings of N-4.8 and N-4.9.
    let summary = lint(&program("G77 @\n"));
    assert_eq!(
        (summary.errors(), summary.warnings(), summary.infos()),
        (0, 4, 0)
    );
    assert!(summary.is_clean());

    let summary = lint(&program(""));
    assert_eq!(summary.diagnostics().len(), 2);
    assert!(summary.is_clean());
    let summary = lint(&program("%\nM30\n%\n"));
    assert_eq!(summary.diagnostics().len(), 0);
    assert_eq!(summary.clone().into_diagnostics(), summary.diagnostics());
}

#[test]
fn n2_1_the_severities_are_those_of_the_lexer() {
    // One type: a lint severity is a lexer severity.
    let info: nclex::lex::Severity = Severity::Info;
    assert!(info < nclex::lex::Severity::Warning);
    // A lexer diagnostic and lint's report of it compare directly.
    let dialect = Dialect::fanuc_mill();
    let lexer = nclex::lex::tokens("X1 @", &dialect)
        .find_map(|token| token.diagnostic())
        .unwrap();
    let summary = Lint::new()
        .only(["unexpected-char"])
        .run(&program("X1 @\n"));
    assert_eq!(summary.diagnostics()[0].severity(), lexer.severity());
}

#[test]
fn n2_1_severities_rank_error_warning_info() {
    assert!(Severity::Error > Severity::Warning);
    assert!(Severity::Warning > Severity::Info);
    let names: Vec<_> = [Severity::Error, Severity::Warning, Severity::Info]
        .iter()
        .map(|s| (s.as_str(), s.to_string()))
        .collect();
    assert_eq!(
        names,
        [
            ("error", "error".to_owned()),
            ("warning", "warning".to_owned()),
            ("info", "info".to_owned())
        ]
    );
}

// --------------------------------------------------------------------- N-2.8

/// Every built-in rule, in the order of `Lint::new`.
fn built_in_rules() -> Vec<Box<dyn Rule>> {
    vec![
        Box::new(ParseIssues::default()),
        Box::new(DuplicateAddress::default()),
        Box::new(UnknownCode::default()),
        Box::new(CompWithoutOffset::default()),
        Box::new(LengthCompWithoutOffset::default()),
        Box::new(CuttingWithoutSpindle::default()),
        Box::new(SpeedWithoutSpindle::default()),
        Box::new(IncrementalNotRestored::default()),
        Box::new(FeedMissing::default()),
        Box::new(ToolNotChanged::default()),
        Box::new(MissingProgramEnd::default()),
        Box::new(MissingDelimiter::default()),
        Box::new(ArcProblems::default()),
        Box::new(CycleWithoutCancel::default()),
        Box::new(ModalGroupConflict::default()),
        Box::new(AxisWordsConflict::default()),
        Box::new(ZeroRadiusArc::default()),
        Box::new(TooManyMCodes::default()),
        Box::new(ImpliedPoint::default()),
        Box::new(ClampedAxisMoves::default()),
    ]
}

/// The table of N-2.8.
const CATEGORIES: [(Category, &[&str]); 3] = [
    (
        Category::Syntax,
        &[
            "unclosed-comment",
            "word-no-value",
            "bad-macro",
            "unexpected-char",
            "number-out-of-range",
            "number-without-point",
        ],
    ),
    (
        Category::Structure,
        &[
            "duplicate-address",
            "unknown-code",
            "length-comp-without-offset",
            "missing-program-end",
            "missing-delimiter",
            "modal-group-conflict",
            "axis-words-conflict",
            "too-many-m-codes",
        ],
    ),
    (
        Category::Modal,
        &[
            "comp-without-offset",
            "cutting-without-spindle",
            "speed-without-spindle",
            "incremental-not-restored",
            "feed-missing",
            "tool-not-changed",
            "cycle-without-cancel",
            "arc-r-and-ijk",
            "arc-no-center",
            "arc-r-full-circle",
            "arc-r-too-small",
            "arc-radius-mismatch",
            "arc-zero-radius",
            "clamped-axis-moves",
        ],
    ),
];

fn category_of(code: &str) -> Option<Category> {
    CATEGORIES
        .iter()
        .find(|(_, codes)| codes.contains(&code))
        .map(|&(category, _)| category)
}

#[test]
fn n2_8_three_categories_in_order_named_in_lower_case() {
    assert!(Category::Syntax < Category::Structure);
    assert!(Category::Structure < Category::Modal);
    let names: Vec<_> = [Category::Syntax, Category::Structure, Category::Modal]
        .iter()
        .map(|c| (c.as_str(), c.to_string()))
        .collect();
    assert_eq!(
        names,
        [
            ("syntax", "syntax".to_owned()),
            ("structure", "structure".to_owned()),
            ("modal", "modal".to_owned())
        ]
    );
}

#[test]
fn n2_8_every_built_in_code_has_its_category() {
    let rules = built_in_rules();
    let codes: Vec<_> = rules
        .iter()
        .flat_map(|rule| rule.codes().iter().copied())
        .collect();
    assert_eq!(codes, Lint::new().codes().collect::<Vec<_>>());
    for rule in &rules {
        for &code in rule.codes() {
            assert_eq!(category_of(code), Some(rule.category()), "{code}");
        }
    }
    // The table has every code, once.
    let mut table: Vec<_> = CATEGORIES
        .iter()
        .flat_map(|(_, codes)| codes.iter().copied())
        .collect();
    let mut codes = codes;
    table.sort_unstable();
    codes.sort_unstable();
    assert_eq!(table, codes);
}

/// A rule of a caller's own, in the given category: an info on every line.
struct Own(Category);

impl Rule for Own {
    fn codes(&self) -> &'static [&'static str] {
        &["own"]
    }

    fn category(&self) -> Category {
        self.0
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        cx.report(Some(line.index()), Severity::Info, "own", "own");
    }
}

#[test]
fn n2_8_a_diagnostic_has_the_category_of_its_rule() {
    let summary = lint(&program("G0 X1 X2 @\nG77\nG1 X3\n"));
    let found: Vec<_> = summary
        .diagnostics()
        .iter()
        .map(|d| (d.code(), d.category()))
        .collect();
    for &(code, category) in &found {
        assert_eq!(category_of(code), Some(category), "{code}");
    }
    for category in [Category::Syntax, Category::Structure, Category::Modal] {
        assert!(found.iter().any(|&(_, c)| c == category), "{category}");
    }

    // A rule of a caller's own gives its category to what it reports.
    for category in [Category::Syntax, Category::Structure, Category::Modal] {
        let summary = Lint::empty().with_rule(Own(category)).run(&program("A\n"));
        assert_eq!(summary.diagnostics()[0].category(), category);
    }
}

// --------------------------------------------------------------------- N-3.1

fn issues(source: &str) -> Found {
    run(ParseIssues::default(), source)
}

fn issue(
    line: usize,
    severity: Severity,
    code: &str,
    message: &str,
) -> (Option<usize>, Severity, String, String) {
    (Some(line), severity, code.to_owned(), message.to_owned())
}

#[test]
fn n3_1_every_lexer_diagnostic_with_its_severity_and_message() {
    assert_eq!(
        issues("G0 X1\nG1 X2 (feed\n"),
        [issue(
            1,
            Severity::Error,
            "unclosed-comment",
            "unclosed '(' comment"
        )]
    );
    assert_eq!(
        issues("ABC\n"),
        [issue(
            0,
            Severity::Error,
            "word-no-value",
            "address 'ABC' without a numeric value"
        )]
    );
    assert_eq!(
        issues("G0 X\n"),
        [issue(
            0,
            Severity::Error,
            "word-no-value",
            "address 'X' without a numeric value"
        )]
    );
    assert_eq!(
        issues("#\n"),
        [issue(
            0,
            Severity::Error,
            "bad-macro",
            "'#' not followed by a variable number"
        )]
    );
    assert_eq!(
        issues("G0 X1 @\n"),
        [issue(
            0,
            Severity::Warning,
            "unexpected-char",
            "unexpected character '@'"
        )]
    );
    assert_eq!(
        issues("X1234567890123456789\n"),
        [issue(
            0,
            Severity::Warning,
            "number-out-of-range",
            "number 'X1234567890123456789' is out of range"
        )]
    );
}

#[test]
fn n3_1_in_the_order_of_the_tokens() {
    // Equal in line, severity and code, they keep the order of the tokens.
    assert_eq!(
        messages(ParseIssues::default(), "X1 @ $ ?\n"),
        [
            "unexpected character '@'",
            "unexpected character '$'",
            "unexpected character '?'"
        ]
    );
    // Otherwise errors come first, then codes as bytes.
    assert_eq!(
        messages(ParseIssues::default(), "@ ABC X1 (open\n"),
        [
            "unclosed '(' comment",
            "address 'ABC' without a numeric value",
            "unexpected character '@'"
        ]
    );
}

#[test]
fn n3_1_text_is_quoted_as_python_repr() {
    assert_eq!(
        messages(ParseIssues::default(), "X1 '\n"),
        ["unexpected character \"'\""]
    );
    assert_eq!(
        messages(ParseIssues::default(), "X1 \"\n"),
        ["unexpected character '\"'"]
    );
    assert_eq!(
        messages(ParseIssues::default(), "X1 \\\n"),
        ["unexpected character '\\\\'"]
    );
    assert_eq!(
        messages(ParseIssues::default(), "X1 \u{1}\n"),
        ["unexpected character '\\x01'"]
    );
    assert_eq!(
        messages(ParseIssues::default(), "X1 \u{7f}\n"),
        ["unexpected character '\\x7f'"]
    );
    // N-6.6: only control characters are escaped.
    assert_eq!(
        messages(ParseIssues::default(), "X1 \u{85}\n"),
        ["unexpected character '\\x85'"]
    );
    assert_eq!(
        messages(ParseIssues::default(), "X1 é\n"),
        ["unexpected character 'é'"]
    );
    assert_eq!(
        messages(ParseIssues::default(), "X1 \u{a0}\n"),
        ["unexpected character '\u{a0}'"]
    );
}

#[test]
fn n3_1_a_clean_line_has_no_issues() {
    assert_eq!(
        issues("%\nO1 (part)\nN10 G0 X1 Y#1 Z[#2+1]\n/M1\nM30\n%\n"),
        Found::new()
    );
}

// --------------------------------------------------------------------- N-3.2

fn duplicates(source: &str) -> Found {
    run(DuplicateAddress::default(), source)
}

#[test]
fn n3_2_one_error_per_repeated_address() {
    assert_eq!(
        duplicates("G0 X1\nG1 X1. Y2 X2. Y3 Z1 X3\n"),
        [
            issue(
                1,
                Severity::Error,
                "duplicate-address",
                "address X appears 3 times"
            ),
            issue(
                1,
                Severity::Error,
                "duplicate-address",
                "address Y appears 2 times"
            ),
        ]
    );
}

#[test]
fn n3_2_in_the_order_of_each_address_first_word() {
    assert_eq!(
        messages(DuplicateAddress::default(), "Y1 X1 Y2 X2\n"),
        ["address Y appears 2 times", "address X appears 2 times"]
    );
}

#[test]
fn n3_2_g_and_m_may_repeat() {
    assert_eq!(duplicates("G0 G90 G54 M3 M8\n"), Found::new());
}

#[test]
fn n3_2_the_address_in_upper_case_whatever_the_value() {
    assert_eq!(
        messages(DuplicateAddress::default(), "x1 X#1\n"),
        ["address X appears 2 times"]
    );
    assert_eq!(
        messages(DuplicateAddress::default(), "F[#1] f1234567890123456789\n"),
        ["address F appears 2 times"]
    );
}

#[test]
fn n3_2_block_numbers_and_comments_are_not_words() {
    assert_eq!(duplicates("N10 N20 G0 X1 (X2)\n"), Found::new());
    let shop = Dialect::new("shop")
        .unwrap()
        .with_block_address('Q')
        .unwrap();
    let summary = Lint::empty()
        .with_rule(DuplicateAddress::default())
        .run(&Program::new("Q1 Q2 N1 N2\n", shop).unwrap());
    assert_eq!(
        found(summary.diagnostics()),
        [(
            Some(0),
            Severity::Error,
            "duplicate-address",
            "address N appears 2 times"
        )]
    );
}

// --------------------------------------------------------------------- N-3.3

fn unknown(source: &str) -> Found {
    run(UnknownCode::default(), source)
}

#[test]
fn n3_3_a_code_the_complete_table_does_not_know() {
    assert_eq!(
        unknown("G0 X1\nG77 M3 M777\n"),
        [
            issue(
                1,
                Severity::Warning,
                "unknown-code",
                "G77 is not in profile fanuc-mill"
            ),
            issue(
                1,
                Severity::Warning,
                "unknown-code",
                "M777 is not in profile fanuc-mill"
            ),
        ]
    );
}

#[test]
fn n3_3_the_word_as_written_and_codes_by_value() {
    assert_eq!(
        messages(UnknownCode::default(), "g077 G00 G0.0 G01.\n"),
        ["g077 is not in profile fanuc-mill"]
    );
    let haas = Program::new("G300\n", Dialect::haas_mill()).unwrap();
    let summary = Lint::empty().with_rule(UnknownCode::default()).run(&haas);
    assert_eq!(
        summary.diagnostics()[0].message(),
        "G300 is not in profile haas-mill"
    );
}

#[test]
fn n3_3_expressions_and_numbers_out_of_range_are_not_judged() {
    assert_eq!(unknown("G#1 M[#2] G1234567890123456789\n"), Found::new());
}

#[test]
fn n3_3_a_table_that_is_not_complete_is_not_judged() {
    let shop = Dialect::fanuc_mill()
        .with_complete_table('G', false)
        .unwrap();
    let summary = Lint::empty()
        .with_rule(UnknownCode::default())
        .run(&Program::new("G77 M777\n", shop).unwrap());
    let messages: Vec<_> = summary
        .diagnostics()
        .iter()
        .map(Diagnostic::message)
        .collect();
    assert_eq!(messages, ["M777 is not in profile fanuc-mill"]);
    let open = Dialect::fanuc_mill()
        .with_complete_table('G', false)
        .unwrap()
        .with_complete_table('M', false)
        .unwrap();
    let summary = Lint::empty()
        .with_rule(UnknownCode::default())
        .run(&Program::new("G77 M777\n", open).unwrap());
    let nothing: &[Diagnostic] = &[];
    assert_eq!(summary.diagnostics(), nothing);
}

#[test]
fn n3_rules_codes() {
    assert_eq!(
        ParseIssues::default().codes(),
        [
            "unclosed-comment",
            "word-no-value",
            "bad-macro",
            "unexpected-char",
            "number-out-of-range"
        ]
    );
    assert_eq!(DuplicateAddress::default().codes(), ["duplicate-address"]);
    assert_eq!(UnknownCode::default().codes(), ["unknown-code"]);
}
