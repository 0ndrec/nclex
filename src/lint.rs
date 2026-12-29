//! Lint: what a control would refuse in a program, or what is probably a
//! mistake ([lint specification](https://github.com/0ndrec/nclex/blob/main/docs/spec/lint.md)).
//!
//! Lint walks the states of a program once and shows every [`Rule`] each line
//! and its state, then the end of the program. It never changes the program
//! and never executes it.
//!
//! ```
//! use nclex::dialect::Dialect;
//! use nclex::lint::{Severity, lint};
//! use nclex::program::Program;
//!
//! let program = Program::new("G0 X1 X2\nG77\nG1 X3\n", Dialect::fanuc_mill())?;
//! let summary = lint(&program);
//! let found: Vec<_> = summary
//!     .diagnostics()
//!     .iter()
//!     .map(|d| (d.line(), d.severity(), d.code(), d.message()))
//!     .collect();
//! assert_eq!(
//!     found,
//!     [
//!         (None, Severity::Warning, "missing-delimiter", "program has no % delimiter line"),
//!         (None, Severity::Warning, "missing-program-end", "no M02 or M30 in the program"),
//!         (Some(0), Severity::Error, "duplicate-address", "address X appears 2 times"),
//!         (Some(1), Severity::Warning, "unknown-code", "G77 is not in profile fanuc-mill"),
//!         (Some(2), Severity::Error, "feed-missing", "feed move with no F word in effect"),
//!         (
//!             Some(2),
//!             Severity::Warning,
//!             "cutting-without-spindle",
//!             "feed move before M03/M04 starts the spindle",
//!         ),
//!     ]
//! );
//! assert!(!summary.is_clean());
//! # Ok::<(), nclex::program::ProgramError>(())
//! ```

use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::string::{String, ToString as _};
use alloc::vec::Vec;
use core::fmt::{self, Write as _};

use crate::dialect::{AXIS_WORDS, Dialect, Effects, GROUP_NAMES, GROUPS, WordRole, group};
use crate::lex::Token;
use crate::lex::{DiagnosticCode, LineKind, TokenKind, Value};
use crate::modal::{Compensation, Distance, Effect, LengthCompensation, Motion, Spindle};
use crate::number::Decimal;
use crate::path::{CentreWords, centre_from_words, radius_mismatch, radius_reaches};
use crate::program::{Line, Program, SeeTokens};
use crate::state::{State, States, states};

/// How serious a [`Diagnostic`] is (N-2.1): the severity of the lexer's
/// diagnostics too, one type for both.
pub use crate::lex::Severity;

/// What a [`Rule`] needs to judge a line (N-2.8), and so the category of
/// every code it reports. There are three, in this order, and no others.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Category, lint};
/// use nclex::program::Program;
///
/// let program = Program::new("%\nG0 X1 X2 @\nG1 X3\nM30\n%\n", Dialect::fanuc_mill())?;
/// let found: Vec<_> = lint(&program)
///     .diagnostics()
///     .iter()
///     .map(|d| (d.code(), d.category()))
///     .collect();
/// assert_eq!(found, [
///     ("duplicate-address", Category::Structure),
///     ("unexpected-char", Category::Syntax),
///     ("feed-missing", Category::Modal),
///     ("cutting-without-spindle", Category::Modal),
/// ]);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// How a line is written: what the lexer finds and the written form of a
    /// word.
    Syntax,
    /// What the words of one block mean together, and which blocks the
    /// program has, from the dialect's data, without the modal state.
    Structure,
    /// The modal state of lines, positions and arcs included.
    Modal,
}

impl Category {
    /// The category's name: `"syntax"`, `"structure"` or `"modal"`.
    ///
    /// ```
    /// use nclex::lint::Category;
    ///
    /// assert_eq!(Category::Structure.as_str(), "structure");
    /// assert_eq!(Category::Modal.to_string(), "modal");
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::Structure => "structure",
            Self::Modal => "modal",
        }
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One finding of lint (N-2.1): a line, a severity, a stable code, its
/// category and a message for people.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Severity, lint};
/// use nclex::program::Program;
///
/// let program = Program::new("%\nG0 X1 (rapid\nM30\n%\n", Dialect::fanuc_mill())?;
/// let summary = lint(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.line(), Some(1));
/// assert_eq!(diagnostic.severity(), Severity::Error);
/// assert_eq!(diagnostic.code(), "unclosed-comment");
/// assert_eq!(diagnostic.message(), "unclosed '(' comment");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Diagnostic {
    line: Option<usize>,
    severity: Severity,
    code: &'static str,
    category: Category,
    message: String,
}

impl Diagnostic {
    /// The index of the line the finding is about, or `None` for a finding
    /// about the whole program.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nG0 X1\nY1 Y2\nM30\n%\n", Dialect::fanuc_mill())?;
    /// assert_eq!(lint(&program).diagnostics()[0].line(), Some(2));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn line(&self) -> Option<usize> {
        self.line
    }

    /// How serious the finding is.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::{Severity, lint};
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nG0 X1 @\nM30\n%\n", Dialect::fanuc_mill())?;
    /// assert_eq!(lint(&program).diagnostics()[0].severity(), Severity::Warning);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    /// The stable kebab-case identifier of the finding, for programs to read.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nG0 X1 @\nM30\n%\n", Dialect::fanuc_mill())?;
    /// assert_eq!(lint(&program).diagnostics()[0].code(), "unexpected-char");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    /// The category of the code, that of the rule that reported it (N-2.8).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::{Category, lint};
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nG0 X1 @\nM30\n%\n", Dialect::fanuc_mill())?;
    /// assert_eq!(lint(&program).diagnostics()[0].category(), Category::Syntax);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn category(&self) -> Category {
        self.category
    }

    /// The message, English text for people.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nG0 X1 @\nM30\n%\n", Dialect::fanuc_mill())?;
    /// assert_eq!(lint(&program).diagnostics()[0].message(), "unexpected character '@'");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The diagnostic with the program it is about, to serialise to nctab's
    /// fields (N-2.6): `line` (the index plus 1, or 0 for the whole program),
    /// `severity`, `code`, `message`, `block` (the block number of the line,
    /// or null) and `text` (the line without its terminator, or `""`).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nN10 X1 X2\nM30\n%\n", Dialect::fanuc_mill())?;
    /// let summary = lint(&program);
    /// let json = serde_json::to_string(&summary.diagnostics()[0].in_program(&program))?;
    /// assert_eq!(
    ///     json,
    ///     r#"{"line":2,"severity":"error","code":"duplicate-address","message":"address X appears 2 times","block":10,"text":"N10 X1 X2"}"#
    /// );
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[cfg(feature = "serde")]
    #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
    #[must_use]
    pub const fn in_program<'a>(&'a self, program: &'a Program) -> InProgram<'a> {
        InProgram {
            diagnostic: self,
            program,
        }
    }
}

/// A diagnostic with its program, which serialises to nctab's fields (N-2.6);
/// made by [`Diagnostic::in_program`].
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::lint;
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X1\n", Dialect::fanuc_mill())?;
/// let summary = lint(&program);
/// let records: Vec<_> = summary.diagnostics().iter().map(|d| d.in_program(&program)).collect();
/// let json = serde_json::to_value(&records)?;
/// assert_eq!(json[0]["line"], 0);
/// assert_eq!(json[0]["text"], "");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[cfg(feature = "serde")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
#[derive(Debug, Clone, Copy)]
pub struct InProgram<'a> {
    diagnostic: &'a Diagnostic,
    program: &'a Program,
}

#[cfg(feature = "serde")]
impl serde::Serialize for InProgram<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct as _;

        let diagnostic = self.diagnostic;
        let line = diagnostic.line.and_then(|index| self.program.line(index));
        let number = diagnostic.line.map_or(0, |index| index.saturating_add(1));
        let mut record = serializer.serialize_struct("Diagnostic", 6)?;
        record.serialize_field("line", &number)?;
        record.serialize_field("severity", diagnostic.severity.as_str())?;
        record.serialize_field("code", diagnostic.code)?;
        record.serialize_field("message", &diagnostic.message)?;
        record.serialize_field("block", &line.and_then(|line| line.facts().block_number()))?;
        record.serialize_field("text", line.map_or("", |line| line.content()))?;
        record.end()
    }
}

/// A check that lint runs (N-2.2). A rule is shown every line of the program
/// with its state, in order, until it says it is [`done`](Self::done); then
/// the end of the program. It reports what it finds through the [`Context`].
///
/// A rule is made for one program: [`Lint::run`] consumes it.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Category, Context, Lint, Rule, Severity};
/// use nclex::program::{Line, Program};
/// use nclex::state::State;
///
/// /// An info on every line that moves.
/// struct Moves;
///
/// impl Rule for Moves {
///     fn codes(&self) -> &'static [&'static str] {
///         &["moves"]
///     }
///
///     fn category(&self) -> Category {
///         Category::Modal
///     }
///
///     fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
///         if state.moves() {
///             cx.report(Some(line.index()), Severity::Info, "moves", "the machine moves");
///         }
///     }
/// }
///
/// let program = Program::new("G0 X1\nM5\nG1 X2 F100\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(Moves).run(&program);
/// let lines: Vec<_> = summary.diagnostics().iter().map(|d| d.line()).collect();
/// assert_eq!(lines, [Some(0), Some(2)]);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
pub trait Rule {
    /// Every code the rule may report, so that a selection of codes
    /// ([`Lint::only`]) can leave the rule out (N-2.4).
    ///
    /// ```
    /// use nclex::lint::{DuplicateAddress, Rule};
    ///
    /// assert_eq!(DuplicateAddress::default().codes(), ["duplicate-address"]);
    /// ```
    fn codes(&self) -> &'static [&'static str];

    /// The rule's category, which every code it reports has (N-2.8): what it
    /// needs to judge a line. A selection of categories
    /// ([`Lint::only_in`]) can leave the rule out (N-2.4).
    ///
    /// ```
    /// use nclex::lint::{ArcProblems, Category, DuplicateAddress, ParseIssues, Rule};
    ///
    /// assert_eq!(ParseIssues::default().category(), Category::Syntax);
    /// assert_eq!(DuplicateAddress::default().category(), Category::Structure);
    /// assert_eq!(ArcProblems::default().category(), Category::Modal);
    /// ```
    fn category(&self) -> Category;

    /// Shows the rule one line and its state.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::{Category, Context, Lint, Rule, Severity};
    /// use nclex::program::{Line, Program};
    /// use nclex::state::State;
    ///
    /// /// An error on every line with more than 20 characters.
    /// struct Long;
    ///
    /// impl Rule for Long {
    ///     fn codes(&self) -> &'static [&'static str] {
    ///         &["long-line"]
    ///     }
    ///
    ///     fn category(&self) -> Category {
    ///         Category::Syntax
    ///     }
    ///
    ///     fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
    ///         let length = line.content().chars().count();
    ///         if length > 20 {
    ///             let message = format!("{length} characters");
    ///             cx.report(Some(line.index()), Severity::Error, "long-line", message);
    ///         }
    ///     }
    /// }
    ///
    /// let program = Program::new("G0 X1\nG1 X100.000 Y200.000 F1000\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::empty().with_rule(Long).run(&program);
    /// assert_eq!(summary.diagnostics()[0].message(), "26 characters");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State);

    /// Shows the rule the end of the program: its last line and that line's
    /// state once more (a program has at least one line, P-2.1). It comes
    /// once, after every line, also to a rule that is [`done`](Self::done).
    /// By default it reports nothing.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::{Category, Context, Lint, Rule, Severity};
    /// use nclex::modal::Distance;
    /// use nclex::program::{Line, Program};
    /// use nclex::state::State;
    ///
    /// /// A warning when the program ends incremental.
    /// struct EndsIncremental;
    ///
    /// impl Rule for EndsIncremental {
    ///     fn codes(&self) -> &'static [&'static str] {
    ///         &["ends-incremental"]
    ///     }
    ///
    ///     fn category(&self) -> Category {
    ///         Category::Modal
    ///     }
    ///
    ///     fn line(&mut self, _: &mut Context<'_>, _: Line<'_>, _: &State) {}
    ///
    ///     fn end(&mut self, cx: &mut Context<'_>, last: Line<'_>, state: &State) {
    ///         if state.distance() == Distance::Incremental {
    ///             let at = Some(last.index());
    ///             cx.report(at, Severity::Warning, "ends-incremental", "G91 at the end");
    ///         }
    ///     }
    /// }
    ///
    /// let program = Program::new("G91\nG0 X1\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::empty().with_rule(EndsIncremental).run(&program);
    /// assert_eq!(summary.diagnostics()[0].line(), Some(1));
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    fn end(&mut self, cx: &mut Context<'_>, last: Line<'_>, state: &State) {
        let _ = (cx, last, state);
    }

    /// Whether the rule has seen enough: it is then shown no more lines, but
    /// still the [`end`](Self::end). Asked before every line; by default never.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::{Category, Context, Lint, Rule, Severity};
    /// use nclex::program::{Line, Program};
    /// use nclex::state::State;
    ///
    /// /// An info on the first line that moves, and no more.
    /// #[derive(Default)]
    /// struct FirstMove {
    ///     found: bool,
    /// }
    ///
    /// impl Rule for FirstMove {
    ///     fn codes(&self) -> &'static [&'static str] {
    ///         &["first-move"]
    ///     }
    ///
    ///     fn category(&self) -> Category {
    ///         Category::Modal
    ///     }
    ///
    ///     fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
    ///         if state.moves() {
    ///             cx.report(Some(line.index()), Severity::Info, "first-move", "first move");
    ///             self.found = true;
    ///         }
    ///     }
    ///
    ///     fn done(&self) -> bool {
    ///         self.found
    ///     }
    /// }
    ///
    /// let program = Program::new("M3\nG0 X1\nG0 X2\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::empty().with_rule(FirstMove::default()).run(&program);
    /// assert_eq!(summary.diagnostics().len(), 1);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    fn done(&self) -> bool {
        false
    }
}

/// What a [`Rule`] is given to report with: the dialect of the program and
/// the selection of codes.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Category, Context, Lint, Rule, Severity};
/// use nclex::program::{Line, Program};
/// use nclex::state::State;
///
/// /// The dialect's name, on the first line.
/// struct Name;
///
/// impl Rule for Name {
///     fn codes(&self) -> &'static [&'static str] {
///         &["name"]
///     }
///
///     fn category(&self) -> Category {
///         Category::Structure
///     }
///
///     fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
///         if line.index() == 0 {
///             let message = cx.dialect().name().to_owned();
///             cx.report(Some(0), Severity::Info, "name", message);
///         }
///     }
/// }
///
/// let program = Program::new("G0 X1\n", Dialect::haas_mill())?;
/// let summary = Lint::empty().with_rule(Name).run(&program);
/// assert_eq!(summary.diagnostics()[0].message(), "haas-mill");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
pub struct Context<'a> {
    dialect: &'a Dialect,
    words: &'a LineWords<'a>,
    chosen: Option<&'a BTreeSet<String>>,
    category: Category,
    found: &'a mut Vec<Diagnostic>,
}

impl fmt::Debug for Context<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Context")
            .field("dialect", &self.dialect.name())
            .field("chosen", &self.chosen)
            .field("category", &self.category)
            .field("found", &self.found.len())
            .finish()
    }
}

impl<'a> Context<'a> {
    /// The line's words, read once for every rule.
    pub(crate) const fn words(&self) -> &'a LineWords<'a> {
        self.words
    }

    /// The dialect of the program.
    ///
    /// ```
    /// use nclex::dialect::{Dialect, WordRole};
    /// use nclex::lint::{Category, Context, Lint, Rule, Severity};
    /// use nclex::program::{Line, Program};
    /// use nclex::state::State;
    ///
    /// /// An info on every line that starts with the dialect's tool address.
    /// struct Tools;
    ///
    /// impl Rule for Tools {
    ///     fn codes(&self) -> &'static [&'static str] {
    ///         &["tool"]
    ///     }
    ///
    ///     fn category(&self) -> Category {
    ///         Category::Structure
    ///     }
    ///
    ///     fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
    ///         let Some(tool) = cx.dialect().address(WordRole::Tool) else {
    ///             return;
    ///         };
    ///         if line.content().starts_with(tool) {
    ///             cx.report(Some(line.index()), Severity::Info, "tool", "tool word");
    ///         }
    ///     }
    /// }
    ///
    /// let program = Program::new("T1 M6\nG0 X1\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::empty().with_rule(Tools).run(&program);
    /// assert_eq!(summary.diagnostics().len(), 1);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn dialect(&self) -> &'a Dialect {
        self.dialect
    }

    /// Whether the caller chose `code` (N-2.4): what [`report`](Self::report)
    /// with another code reports is dropped. Every code is chosen unless the
    /// caller chose some with [`Lint::only`].
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::{Category, Context, Lint, Rule, Severity};
    /// use nclex::program::{Line, Program};
    /// use nclex::state::State;
    ///
    /// struct Both;
    ///
    /// impl Rule for Both {
    ///     fn codes(&self) -> &'static [&'static str] {
    ///         &["first", "second"]
    ///     }
    ///
    ///     fn category(&self) -> Category {
    ///         Category::Structure
    ///     }
    ///
    ///     fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
    ///         // Skips work for a code nobody wants.
    ///         if cx.wants("second") {
    ///             cx.report(Some(line.index()), Severity::Info, "second", "second");
    ///         }
    ///     }
    /// }
    ///
    /// let program = Program::new("G0 X1\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::empty().with_rule(Both).only(["first"]).run(&program);
    /// assert!(summary.diagnostics().is_empty());
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn wants(&self, code: &str) -> bool {
        self.chosen.is_none_or(|chosen| chosen.contains(code))
    }

    /// Reports a finding: about the line with index `line`, or about the
    /// whole program for `None`, in the category of the rule
    /// ([`Rule::category`]). The message is formatted only when the code is
    /// [wanted](Self::wants).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::{Category, Context, Lint, Rule, Severity};
    /// use nclex::program::{Line, Program};
    /// use nclex::state::State;
    ///
    /// /// A whole-program info with the number of lines.
    /// #[derive(Default)]
    /// struct Count(usize);
    ///
    /// impl Rule for Count {
    ///     fn codes(&self) -> &'static [&'static str] {
    ///         &["lines"]
    ///     }
    ///
    ///     fn category(&self) -> Category {
    ///         Category::Structure
    ///     }
    ///
    ///     fn line(&mut self, _: &mut Context<'_>, _: Line<'_>, _: &State) {
    ///         self.0 += 1;
    ///     }
    ///
    ///     fn end(&mut self, cx: &mut Context<'_>, _: Line<'_>, _: &State) {
    ///         cx.report(None, Severity::Info, "lines", format_args!("{} lines", self.0));
    ///     }
    /// }
    ///
    /// let program = Program::new("G0 X1\nG0 X2\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::empty().with_rule(Count::default()).run(&program);
    /// assert_eq!(summary.diagnostics()[0].line(), None);
    /// assert_eq!(summary.diagnostics()[0].message(), "2 lines");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    pub fn report(
        &mut self,
        line: Option<usize>,
        severity: Severity,
        code: &'static str,
        message: impl fmt::Display,
    ) {
        if self.wants(code) {
            self.found.push(Diagnostic {
                line,
                severity,
                code,
                category: self.category,
                message: message.to_string(),
            });
        }
    }
}

/// A run of lint: the rules to run, and the codes and categories to report.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::Lint;
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X1 X2 @\n", Dialect::fanuc_mill())?;
/// let summary = Lint::new().only(["unexpected-char"]).run(&program);
/// assert_eq!(summary.diagnostics().len(), 1);
/// assert_eq!(summary.diagnostics()[0].code(), "unexpected-char");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
pub struct Lint {
    rules: Vec<Box<dyn Rule>>,
    chosen: Option<BTreeSet<String>>,
    categories: Option<BTreeSet<Category>>,
}

impl fmt::Debug for Lint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lint")
            .field("codes", &self.codes().collect::<Vec<_>>())
            .field("chosen", &self.chosen)
            .field("categories", &self.categories)
            .finish_non_exhaustive()
    }
}

impl Default for Lint {
    fn default() -> Self {
        Self::new()
    }
}

impl Lint {
    /// Every built-in rule, every code (N-2.4).
    ///
    /// ```
    /// use nclex::lint::Lint;
    ///
    /// assert!(Lint::new().codes().any(|code| code == "unknown-code"));
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self::empty()
            .with_rule(ParseIssues::default())
            .with_rule(DuplicateAddress::default())
            .with_rule(UnknownCode::default())
            .with_rule(CompWithoutOffset::default())
            .with_rule(LengthCompWithoutOffset::default())
            .with_rule(CuttingWithoutSpindle::default())
            .with_rule(SpeedWithoutSpindle::default())
            .with_rule(IncrementalNotRestored::default())
            .with_rule(FeedMissing::default())
            .with_rule(ToolNotChanged::default())
            .with_rule(MissingProgramEnd::default())
            .with_rule(MissingDelimiter::default())
            .with_rule(ArcProblems::default())
            .with_rule(CycleWithoutCancel::default())
            .with_rule(ModalGroupConflict::default())
            .with_rule(AxisWordsConflict::default())
            .with_rule(ZeroRadiusArc::default())
            .with_rule(TooManyMCodes::default())
            .with_rule(ImpliedPoint::default())
            .with_rule(ClampedAxisMoves::default())
    }

    /// No rule at all, to run only the rules given with
    /// [`with_rule`](Self::with_rule).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::{Lint, UnknownCode};
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1 X2\nG77\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::empty().with_rule(UnknownCode::default()).run(&program);
    /// assert_eq!(summary.warnings(), 1);
    /// assert_eq!(summary.errors(), 0);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            rules: Vec::new(),
            chosen: None,
            categories: None,
        }
    }

    /// Adds a rule, run after those already given.
    ///
    /// ```
    /// use nclex::lint::{DuplicateAddress, Lint, ParseIssues};
    ///
    /// let lint = Lint::empty().with_rule(DuplicateAddress::default());
    /// assert_eq!(lint.codes().collect::<Vec<_>>(), ["duplicate-address"]);
    /// let lint = lint.with_rule(ParseIssues::default());
    /// assert_eq!(lint.codes().count(), 6);
    /// ```
    #[must_use]
    pub fn with_rule(mut self, rule: impl Rule + 'static) -> Self {
        self.rules.push(Box::new(rule));
        self
    }

    /// Reports only the codes given, in place of any chosen before (N-2.4).
    /// A rule none of whose codes is chosen does not run; a code no rule has
    /// chooses nothing ([`codes`](Self::codes) lists those there are).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::Lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1 X2\nG77\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::new().only(["unknown-code"]).run(&program);
    /// assert_eq!(summary.diagnostics()[0].code(), "unknown-code");
    /// assert_eq!(summary.diagnostics().len(), 1);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn only<I>(mut self, codes: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        self.chosen = Some(codes.into_iter().map(Into::into).collect());
        self
    }

    /// Reports only the categories given, in place of any chosen before
    /// (N-2.4, N-2.8). A rule whose category is not chosen does not run.
    /// With [`only`](Self::only) as well, a diagnostic is reported when its
    /// code and its category are both chosen.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::{Category, Lint};
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("G0 X1 X2 @\nG77\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::new().only_in([Category::Syntax]).run(&program);
    /// assert_eq!(summary.diagnostics().len(), 1);
    /// assert_eq!(summary.diagnostics()[0].code(), "unexpected-char");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn only_in(mut self, categories: impl IntoIterator<Item = Category>) -> Self {
        self.categories = Some(categories.into_iter().collect());
        self
    }

    /// The codes of the rules, rule by rule, each rule's in its own order.
    ///
    /// ```
    /// use nclex::lint::Lint;
    ///
    /// let codes: Vec<_> = Lint::new().codes().collect();
    /// assert_eq!(codes.first(), Some(&"unclosed-comment"));
    /// assert_eq!(codes.last(), Some(&"clamped-axis-moves"));
    /// ```
    pub fn codes(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.rules
            .iter()
            .flat_map(|rule| rule.codes().iter().copied())
    }

    /// Lints `program` in one walk (N-2.2) and returns the diagnostics in
    /// order (N-2.3) with their counts (N-2.5).
    ///
    /// Diagnostics are sorted by line, whole-program findings first; then by
    /// rank of severity, errors first; then by code. Those equal in all three
    /// keep the order of their rules, and of reporting within a rule.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::Lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nG77 @\nG0 X1 X2\nM30\n%\n", Dialect::fanuc_mill())?;
    /// let summary = Lint::new().run(&program);
    /// let codes: Vec<_> = summary.diagnostics().iter().map(|d| d.code()).collect();
    /// assert_eq!(codes, ["unexpected-char", "unknown-code", "duplicate-address"]);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn run(self, program: &Program) -> Summary {
        let chosen = self.chosen;
        let categories = self.categories;
        // Each rule with its category, asked once, and what it found.
        let mut rules: Vec<(Box<dyn Rule>, Category, Vec<Diagnostic>)> = self
            .rules
            .into_iter()
            .map(|rule| {
                let category = rule.category();
                (rule, category, Vec::new())
            })
            .filter(|(rule, category, _)| {
                chosen
                    .as_ref()
                    .is_none_or(|chosen| rule.codes().iter().any(|&code| chosen.contains(code)))
                    && categories
                        .as_ref()
                        .is_none_or(|categories| categories.contains(category))
            })
            .collect();
        let dialect = program.dialect();
        let chosen = chosen.as_ref();
        let mut walk = states(program);
        let mut words = LineWords::new();
        let mut last = None;
        loop {
            words.clear();
            let Some((line, kind)) = walk.advance_seeing(&mut words) else {
                break;
            };
            words.line = Some(line);
            words.kind = kind;
            words.effects = line_effects(&walk, &words);
            for (rule, category, found) in &mut rules {
                if !rule.done() {
                    let mut cx = Context {
                        dialect,
                        words: &words,
                        chosen,
                        category: *category,
                        found,
                    };
                    rule.line(&mut cx, line, walk.state());
                }
            }
            last = Some(line);
        }
        // A program has at least one line (P-2.1).
        if let Some(last) = last {
            words.clear();
            for (rule, category, found) in &mut rules {
                let mut cx = Context {
                    dialect,
                    words: &words,
                    chosen,
                    category: *category,
                    found,
                };
                rule.end(&mut cx, last, walk.state());
            }
        }
        let mut diagnostics: Vec<Diagnostic> =
            rules.into_iter().flat_map(|(.., found)| found).collect();
        diagnostics.sort_by(|a, b| {
            a.line
                .cmp(&b.line)
                .then_with(|| b.severity.cmp(&a.severity))
                .then_with(|| a.code.as_bytes().cmp(b.code.as_bytes()))
        });
        Summary::new(diagnostics)
    }
}

/// Lints `program` with every built-in rule: `Lint::new().run(program)`.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::lint;
/// use nclex::program::Program;
///
/// let program = Program::new("%\nO1\nG0 X1\nM30\n%\n", Dialect::fanuc_mill())?;
/// assert!(lint(&program).diagnostics().is_empty());
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[must_use]
pub fn lint(program: &Program) -> Summary {
    Lint::new().run(program)
}

/// The result of lint (N-2.5): the diagnostics in order and how many there
/// are of each severity.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::lint;
/// use nclex::program::Program;
///
/// let program = Program::new("%\nG0 X1 X2 @\nG77 S100\nM30\n%\n", Dialect::fanuc_mill())?;
/// let summary = lint(&program);
/// assert_eq!((summary.errors(), summary.warnings(), summary.infos()), (1, 2, 1));
/// assert!(!summary.is_clean());
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Summary {
    diagnostics: Vec<Diagnostic>,
    errors: usize,
    warnings: usize,
    infos: usize,
}

impl Summary {
    fn new(diagnostics: Vec<Diagnostic>) -> Self {
        let count = |severity| {
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == severity)
                .count()
        };
        let (errors, warnings, infos) = (
            count(Severity::Error),
            count(Severity::Warning),
            count(Severity::Info),
        );
        Self {
            diagnostics,
            errors,
            warnings,
            infos,
        }
    }

    /// The diagnostics, in order (N-2.3).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nG0 X1\nY1 Y2\nM30\n%\n", Dialect::fanuc_mill())?;
    /// let summary = lint(&program);
    /// assert_eq!(summary.diagnostics()[0].message(), "address Y appears 2 times");
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// The diagnostics, in order, by value.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nG0 X1\nY1 Y2\nM30\n%\n", Dialect::fanuc_mill())?;
    /// let diagnostics = lint(&program).into_diagnostics();
    /// assert_eq!(diagnostics.len(), 1);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }

    /// How many diagnostics are errors.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("X1 X2\nY1 Y2\n", Dialect::fanuc_mill())?;
    /// assert_eq!(lint(&program).errors(), 2);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn errors(&self) -> usize {
        self.errors
    }

    /// How many diagnostics are warnings.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nG77 M777\nM30\n%\n", Dialect::fanuc_mill())?;
    /// assert_eq!(lint(&program).warnings(), 2);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn warnings(&self) -> usize {
        self.warnings
    }

    /// How many diagnostics are infos.
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// let program = Program::new("%\nS100\nM30\n%\n", Dialect::fanuc_mill())?;
    /// assert_eq!(lint(&program).infos(), 1);
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn infos(&self) -> usize {
        self.infos
    }

    /// Whether the program is clean: it has no errors (N-2.5).
    ///
    /// ```
    /// use nclex::dialect::Dialect;
    /// use nclex::lint::lint;
    /// use nclex::program::Program;
    ///
    /// // Warnings leave a program clean.
    /// let program = Program::new("G77\n", Dialect::fanuc_mill())?;
    /// assert!(lint(&program).is_clean());
    /// # Ok::<(), nclex::program::ProgramError>(())
    /// ```
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.errors == 0
    }
}

/// Every diagnostic of the lexer on a line, in the order of the tokens
/// (N-3.1): `unclosed-comment`, `word-no-value` and `bad-macro` are errors,
/// `unexpected-char` and `number-out-of-range` warnings.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Lint, ParseIssues};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X1 ABC\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(ParseIssues::default()).run(&program);
/// assert_eq!(
///     summary.diagnostics()[0].message(),
///     "address 'ABC' without a numeric value"
/// );
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ParseIssues {}

impl Rule for ParseIssues {
    fn codes(&self) -> &'static [&'static str] {
        &[
            "unclosed-comment",
            "word-no-value",
            "bad-macro",
            "unexpected-char",
            "number-out-of-range",
        ]
    }

    fn category(&self) -> Category {
        Category::Syntax
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        if !cx.words().issues {
            return;
        }
        let at = Some(line.index());
        for token in line.tokens() {
            let Some(code) = token.code() else {
                continue;
            };
            let text = Repr(token.text());
            let name = code.as_str();
            match code {
                DiagnosticCode::UnclosedComment => {
                    cx.report(at, Severity::Error, name, "unclosed '(' comment");
                }
                DiagnosticCode::WordNoValue => {
                    cx.report(
                        at,
                        Severity::Error,
                        name,
                        format_args!("address {text} without a numeric value"),
                    );
                }
                DiagnosticCode::BadMacro => {
                    let message = "'#' not followed by a variable number";
                    cx.report(at, Severity::Error, name, message);
                }
                DiagnosticCode::UnexpectedChar => {
                    cx.report(
                        at,
                        Severity::Warning,
                        name,
                        format_args!("unexpected character {text}"),
                    );
                }
                DiagnosticCode::NumberOutOfRange => {
                    cx.report(
                        at,
                        Severity::Warning,
                        name,
                        format_args!("number {text} is out of range"),
                    );
                }
            }
        }
    }
}

/// A line with two or more words of one address other than `G` and `M`
/// (N-3.2): an error `duplicate-address` per such address, in the order of
/// the address's first word.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{DuplicateAddress, Lint};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 G90 X1 Y2 X3 M3 M8\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(DuplicateAddress::default()).run(&program);
/// assert_eq!(summary.diagnostics()[0].message(), "address X appears 2 times");
/// assert_eq!(summary.diagnostics().len(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct DuplicateAddress {}

/// The index of an address letter, `A` to `Z`, among the 26.
fn letter(address: char) -> Option<usize> {
    let index = u32::from(address).checked_sub(u32::from('A'))?;
    usize::try_from(index).ok().filter(|&index| index < 26)
}

impl Rule for DuplicateAddress {
    fn codes(&self) -> &'static [&'static str] {
        &["duplicate-address"]
    }

    fn category(&self) -> Category {
        Category::Structure
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        let block = cx.dialect().block_address();
        let counted = |address: char| address != block && address != 'G' && address != 'M';
        if !cx.words().repeats(counted) {
            return;
        }
        let mut counts = [0_usize; 26];
        let mut repeated = false;
        let mut words = line.tokens();
        while let Some((address, _)) = words.next_word_value() {
            if counted(address) {
                if let Some(count) = letter(address).and_then(|index| counts.get_mut(index)) {
                    *count += 1;
                    repeated |= *count > 1;
                }
            }
        }
        if !repeated {
            return;
        }
        // In the order of each address's first word; a count is reported once.
        let mut words = line.tokens();
        while let Some((address, _)) = words.next_word_value() {
            if counted(address) {
                if let Some(count) = letter(address).and_then(|index| counts.get_mut(index)) {
                    if *count > 1 {
                        cx.report(
                            Some(line.index()),
                            Severity::Error,
                            "duplicate-address",
                            format_args!("address {address} appears {count} times"),
                        );
                    }
                    *count = 0;
                }
            }
        }
    }
}

/// Each `G` or `M` word with a number that the dialect's complete table of
/// its address does not know (N-3.3): a warning `unknown-code`. Expressions,
/// numbers out of range and tables that are not complete are not judged.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Lint, UnknownCode};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 G77 X1 M#1\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(UnknownCode::default()).run(&program);
/// assert_eq!(summary.diagnostics()[0].message(), "G77 is not in profile fanuc-mill");
/// assert_eq!(summary.diagnostics().len(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct UnknownCode {
    /// Whether the dialect knows the whole codes 0 to 127 of `G` (first half)
    /// and `M` (second half): 0 not asked yet, 1 known, 2 unknown. A lint
    /// runs under one dialect, so an answer holds for the whole run.
    known: [u8; 256],
}

impl Default for UnknownCode {
    fn default() -> Self {
        Self { known: [0; 256] }
    }
}

impl UnknownCode {
    /// Whether `dialect` knows `code` of `address`, `whole` being its whole
    /// number if it is one.
    fn knows(
        &mut self,
        dialect: &Dialect,
        address: char,
        code: Decimal,
        whole: Option<i64>,
    ) -> bool {
        let half = usize::from(address == 'M') * 128;
        let slot = whole
            .and_then(|whole| usize::try_from(whole).ok())
            .filter(|&whole| whole < 128)
            .and_then(|whole| self.known.get_mut(half + whole));
        match slot {
            Some(&mut 1) => true,
            Some(&mut 2) => false,
            Some(slot) => {
                let known = dialect.code(address, code).is_some();
                *slot = if known { 1 } else { 2 };
                known
            }
            None => dialect.code(address, code).is_some(),
        }
    }
}

impl Rule for UnknownCode {
    fn codes(&self) -> &'static [&'static str] {
        &["unknown-code"]
    }

    fn category(&self) -> Category {
        Category::Structure
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        let dialect = cx.dialect();
        let block = dialect.block_address();
        let judged = |address: char| {
            (address == 'G' || address == 'M')
                && address != block
                && dialect.has_complete_table(address)
        };
        if !judged('G') && !judged('M') {
            return;
        }
        if let Some(codes) = cx.words().codes() {
            let mut unknown = false;
            for &(address, code, whole) in codes {
                let address = char::from(address);
                unknown |= judged(address) && !self.knows(dialect, address, code, whole);
            }
            if !unknown {
                return;
            }
        }
        for token in line.tokens() {
            if let TokenKind::Word {
                address,
                value: Value::Number(code),
            } = token.kind()
            {
                if judged(address) && dialect.code(address, code).is_none() {
                    cx.report(
                        Some(line.index()),
                        Severity::Warning,
                        "unknown-code",
                        format_args!("{} is not in profile {}", token.text(), dialect.name()),
                    );
                }
            }
        }
    }
}

/// What the built-in rules ask of a line, seen in the walk's own pass over
/// its tokens (N-2.7): how many words each address has, the `G` and `M` codes,
/// the first `R`, `I`, `J` and `K` words, whether the lexer found a problem,
/// and the line's kind. In [`Rule::end`] it holds nothing.
pub(crate) struct LineWords<'p> {
    line: Option<Line<'p>>,
    kind: LineKind,
    counts: [u8; 26],
    /// Address, value and, for a whole number, that number.
    codes: [(u8, Decimal, Option<i64>); LineWords::CODES],
    len: usize,
    centre: CentreWords<'p>,
    issues: bool,
    /// The effects of the line's codes (§ 3), set by [`Lint::run`].
    effects: EffectSet,
}

impl LineWords<'_> {
    /// The codes kept; a line with more is asked its tokens again.
    const CODES: usize = 8;

    fn new() -> Self {
        Self {
            line: None,
            kind: LineKind::Blank,
            counts: [0; 26],
            codes: [(0, Decimal::from_valid_parts(0, 0), None); Self::CODES],
            len: 0,
            centre: CentreWords::default(),
            issues: false,
            effects: EffectSet::EMPTY,
        }
    }

    /// Forgets the last line.
    fn clear(&mut self) {
        self.line = None;
        self.kind = LineKind::Blank;
        self.counts = [0; 26];
        self.len = 0;
        self.centre = CentreWords::default();
        self.issues = false;
        self.effects = EffectSet::EMPTY;
    }
}

impl<'p> SeeTokens<'p> for LineWords<'p> {
    const ACTIVE: bool = true;

    #[inline]
    fn see(&mut self, token: TokenKind<'p>, issue: bool) {
        self.issues |= issue;
        let TokenKind::Word { address, value } = token else {
            return;
        };
        if let Some(count) = letter(address).and_then(|index| self.counts.get_mut(index)) {
            *count = count.saturating_add(1);
        }
        match (address, value) {
            ('G' | 'M', Value::Number(number)) => {
                if let Some(slot) = self.codes.get_mut(self.len) {
                    *slot = (u8::try_from(address).unwrap_or(0), number, number.to_i64());
                }
                self.len = self.len.saturating_add(1);
            }
            ('R', _) => {
                self.centre.radius.get_or_insert(value);
            }
            ('I' | 'J' | 'K', _) => {
                let axis = match address {
                    'I' => 0,
                    'J' => 1,
                    _ => 2,
                };
                if let Some(slot) = self.centre.centre.get_mut(axis) {
                    slot.get_or_insert(value);
                }
            }
            _ => {}
        }
    }
}

impl LineWords<'_> {
    /// Whether the line has a word with `address`, whatever its value.
    fn has(&self, address: char) -> bool {
        letter(address)
            .and_then(|index| self.counts.get(index))
            .is_some_and(|&count| count > 0)
    }

    /// The number of the line's words with `address`, up to 255: a line
    /// with 255 or more is asked its tokens again.
    fn count(&self, address: char) -> u8 {
        letter(address)
            .and_then(|index| self.counts.get(index))
            .copied()
            .unwrap_or(0)
    }

    /// Whether the line has two words or more with `address`.
    fn has_several(&self, address: char) -> bool {
        letter(address)
            .and_then(|index| self.counts.get(index))
            .is_some_and(|&count| count > 1)
    }

    /// Whether some address that `counted` keeps has two words or more.
    fn repeats(&self, counted: impl Fn(char) -> bool) -> bool {
        (b'A'..=b'Z')
            .zip(self.counts)
            .any(|(address, count)| count > 1 && counted(char::from(address)))
    }

    /// Whether the line has `effect` (§ 3): one of its codes has it.
    const fn has_effect(&self, effect: Effect) -> bool {
        self.effects.contains(effect)
    }

    /// The `G` and `M` codes with a number, when there are few enough to keep.
    fn codes(&self) -> Option<&[(u8, Decimal, Option<i64>)]> {
        self.codes.get(..self.len)
    }
}

/// The effects of the codes of a line (§ 3), each effect one bit; the cycles
/// of all codes are one effect.
#[derive(Clone, Copy)]
struct EffectSet(u32);

impl EffectSet {
    const EMPTY: Self = Self(0);

    /// The bit of an effect.
    const fn bit(effect: Effect) -> u32 {
        let index = match effect {
            Effect::Motion(Motion::Rapid) => 0,
            Effect::Motion(Motion::Linear) => 1,
            Effect::Motion(Motion::ArcClockwise) => 2,
            Effect::Motion(Motion::ArcCounterClockwise) => 3,
            Effect::Motion(Motion::Cycle(_)) => 4,
            Effect::CancelCycle => 5,
            Effect::Plane(_) => 6,
            Effect::Distance(Distance::Absolute) => 7,
            Effect::Distance(Distance::Incremental) => 8,
            Effect::Compensation(Compensation::Off) => 9,
            Effect::Compensation(Compensation::Left) => 10,
            Effect::Compensation(Compensation::Right) => 11,
            Effect::LengthCompensation(LengthCompensation::Off) => 12,
            Effect::LengthCompensation(LengthCompensation::Positive) => 13,
            Effect::LengthCompensation(LengthCompensation::Negative) => 14,
            Effect::Units(_) => 15,
            Effect::FeedMode(_) => 16,
            Effect::ReferenceReturn => 17,
            Effect::Spindle(Spindle::Clockwise) => 18,
            Effect::Spindle(Spindle::CounterClockwise) => 19,
            Effect::Spindle(Spindle::Stopped) => 20,
            Effect::Coolant(_) => 21,
            Effect::ToolChange => 22,
            Effect::ProgramEnd => 23,
            Effect::NoMove => 24,
            Effect::Call => 25,
            Effect::SetPosition => 26,
            Effect::SpeedMode(_) => 27,
            Effect::SpeedLimit => 28,
            Effect::AxisClamp(true) => 29,
            Effect::AxisClamp(false) => 30,
        };
        1 << index
    }

    const fn insert(&mut self, effect: Effect) {
        self.0 |= Self::bit(effect);
    }

    const fn contains(self, effect: Effect) -> bool {
        self.0 & Self::bit(effect) != 0
    }
}

/// The effects of the codes of the line `words` saw, from the walk's table.
fn line_effects(walk: &States<'_>, words: &LineWords<'_>) -> EffectSet {
    let mut set = EffectSet::EMPTY;
    let mut add = |address: u8, whole: Option<i64>| {
        if let Some(code) = whole.and_then(|whole| u16::try_from(whole).ok()) {
            for effect in walk.effects(address, code) {
                set.insert(effect);
            }
        }
    };
    if let Some(codes) = words.codes() {
        for &(address, _, whole) in codes {
            add(address, whole);
        }
    } else if let Some(line) = words.line {
        let mut tokens = line.tokens();
        while let Some((address, value)) = tokens.next_word_value() {
            if let ('G' | 'M', Value::Number(number)) = (address, value) {
                add(if address == 'G' { b'G' } else { b'M' }, number.to_i64());
            }
        }
    }
    set
}

/// A code in a message (N-1.5): its address and its value with at least two
/// integer digits.
#[derive(Debug, Clone, Copy)]
struct CodeName(char, u16);

impl fmt::Display for CodeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{:02}", self.0, self.1)
    }
}

/// The codes of `effect` in `dialect` (N-1.5): `G` before `M`, each in
/// increasing value. Only an integer code has effects.
fn codes_of(dialect: &Dialect, effect: Effect) -> impl Iterator<Item = CodeName> + '_ {
    dialect.codes().filter_map(move |(address, code, entry)| {
        let code = u16::try_from(code.to_i64()?).ok()?;
        entry
            .effects()
            .contains(effect)
            .then_some(CodeName(address, code))
    })
}

/// The first code of `effect` in `dialect` (N-1.5).
fn first_code(dialect: &Dialect, effect: Effect) -> Option<CodeName> {
    codes_of(dialect, effect).next()
}

/// The first codes of two effects, those the dialect has, joined by `/`
/// (`M03/M04`).
struct EitherCode(Option<CodeName>, Option<CodeName>);

impl EitherCode {
    fn of(dialect: &Dialect, first: Effect, second: Effect) -> Self {
        Self(first_code(dialect, first), first_code(dialect, second))
    }
}

impl fmt::Display for EitherCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.0, self.1) {
            (Some(first), Some(second)) => write!(f, "{first}/{second}"),
            (Some(code), None) | (None, Some(code)) => write!(f, "{code}"),
            (None, None) => Ok(()),
        }
    }
}

/// The codes that start the spindle (N-4.3, N-4.4); none when no code does.
fn spindle_starts(dialect: &Dialect) -> Option<EitherCode> {
    let starts = EitherCode::of(
        dialect,
        Effect::Spindle(Spindle::Clockwise),
        Effect::Spindle(Spindle::CounterClockwise),
    );
    (starts.0.is_some() || starts.1.is_some()).then_some(starts)
}

/// A line that has the effect `comp-left` or `comp-right` (in the built-in
/// dialects `G41`, `G42`) with no radius-offset word, while its state has no
/// radius offset (N-4.1): a warning `comp-without-offset`.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{CompWithoutOffset, Lint};
/// use nclex::program::Program;
///
/// let program = Program::new("G41 X1\nD1\nG42 X2\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(CompWithoutOffset::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.message(), "cutter compensation without a D word");
/// assert_eq!(summary.diagnostics().len(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct CompWithoutOffset {}

impl Rule for CompWithoutOffset {
    fn codes(&self) -> &'static [&'static str] {
        &["comp-without-offset"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
        let words = cx.words();
        if !words.has_effect(Effect::Compensation(Compensation::Left))
            && !words.has_effect(Effect::Compensation(Compensation::Right))
        {
            return;
        }
        // Without the word, the control takes the offset some other way (N-4).
        let Some(offset) = cx.dialect().address(WordRole::RadiusOffset) else {
            return;
        };
        if !cx.words().has(offset) && state.radius_offset().is_none() {
            cx.report(
                Some(line.index()),
                Severity::Warning,
                "comp-without-offset",
                format_args!("cutter compensation without a {offset} word"),
            );
        }
    }
}

/// A line that has the effect `length-comp-positive` or
/// `length-comp-negative` (in the built-in dialects `G43`, `G44`) with no
/// length-offset word (N-4.2): a warning `length-comp-without-offset`, which
/// names the dialect's codes.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{LengthCompWithoutOffset, Lint};
/// use nclex::program::Program;
///
/// let program = Program::new("G43 Z50\nG43 H1 Z50\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(LengthCompWithoutOffset::default()).run(&program);
/// assert_eq!(summary.diagnostics()[0].message(), "G43/G44 without an H word");
/// assert_eq!(summary.diagnostics().len(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct LengthCompWithoutOffset {}

impl Rule for LengthCompWithoutOffset {
    fn codes(&self) -> &'static [&'static str] {
        &["length-comp-without-offset"]
    }

    fn category(&self) -> Category {
        Category::Structure
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        let positive = Effect::LengthCompensation(LengthCompensation::Positive);
        let negative = Effect::LengthCompensation(LengthCompensation::Negative);
        let words = cx.words();
        if !words.has_effect(positive) && !words.has_effect(negative) {
            return;
        }
        let dialect = cx.dialect();
        let Some(offset) = dialect.address(WordRole::LengthOffset) else {
            return;
        };
        if !words.has(offset) {
            // The line has one of the effects, so the dialect has a code of it.
            let codes = EitherCode::of(dialect, positive, negative);
            cx.report(
                Some(line.index()),
                Severity::Warning,
                "length-comp-without-offset",
                format_args!("{codes} without an {offset} word"),
            );
        }
    }
}

/// The first motion line that is not rapid, if its spindle is stopped
/// (N-4.3): a warning `cutting-without-spindle`. That line decides; the rule
/// is then done.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{CuttingWithoutSpindle, Lint};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X1\nG1 X2 F100\nM3\nG1 X3\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(CuttingWithoutSpindle::default()).run(&program);
/// assert_eq!(summary.diagnostics()[0].line(), Some(1));
/// assert_eq!(summary.diagnostics().len(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct CuttingWithoutSpindle {
    decided: bool,
}

impl Rule for CuttingWithoutSpindle {
    fn codes(&self) -> &'static [&'static str] {
        &["cutting-without-spindle"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
        if !state.moves() || state.motion() == Some(Motion::Rapid) {
            return;
        }
        self.decided = true;
        if state.spindle() == Spindle::Stopped {
            // Only when a code starts the spindle (N-1.5).
            if let Some(starts) = spindle_starts(cx.dialect()) {
                cx.report(
                    Some(line.index()),
                    Severity::Warning,
                    "cutting-without-spindle",
                    format_args!("feed move before {starts} starts the spindle"),
                );
            }
        }
    }

    fn done(&self) -> bool {
        self.decided
    }
}

/// A line with a speed word whose spindle is stopped and that has neither
/// the effect `spindle-cw` nor `spindle-ccw` (in the built-in dialects `M3`,
/// `M4`) nor `speed-limit` (`G50 S3000` on a Fanuc lathe) (N-4.4): an info
/// `speed-without-spindle`. Only when a code of the dialect starts the
/// spindle.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Lint, SpeedWithoutSpindle};
/// use nclex::program::Program;
///
/// let program = Program::new("S1000\nS1200 M3\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(SpeedWithoutSpindle::default()).run(&program);
/// assert_eq!(summary.diagnostics()[0].message(), "S word without M03/M04 on the block");
/// assert_eq!(summary.infos(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct SpeedWithoutSpindle {
    /// No code of the dialect starts the spindle (N-1.5).
    off: bool,
}

impl Rule for SpeedWithoutSpindle {
    fn codes(&self) -> &'static [&'static str] {
        &["speed-without-spindle"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
        let dialect = cx.dialect();
        let Some(speed) = dialect.address(WordRole::Speed) else {
            self.off = true;
            return;
        };
        let words = cx.words();
        if words.has(speed)
            && !words.has_effect(Effect::SpeedLimit)
            && state.spindle() == Spindle::Stopped
            && !words.has_effect(Effect::Spindle(Spindle::Clockwise))
            && !words.has_effect(Effect::Spindle(Spindle::CounterClockwise))
        {
            let Some(starts) = spindle_starts(dialect) else {
                self.off = true;
                return;
            };
            cx.report(
                Some(line.index()),
                Severity::Info,
                "speed-without-spindle",
                format_args!("{speed} word without {starts} on the block"),
            );
        }
    }

    fn done(&self) -> bool {
        self.off
    }
}

/// A program whose last line's state is incremental (N-4.5): a warning
/// `incremental-not-restored` on the last line, naming the dialect's first
/// codes for incremental and absolute (N-1.5).
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{IncrementalNotRestored, Lint};
/// use nclex::program::Program;
///
/// let program = Program::new("G91 G0 X1\nM30\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(IncrementalNotRestored::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.line(), Some(1));
/// assert_eq!(diagnostic.message(), "program ends in G91 (G90 is never restored)");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct IncrementalNotRestored {}

impl Rule for IncrementalNotRestored {
    fn codes(&self) -> &'static [&'static str] {
        &["incremental-not-restored"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, _: &mut Context<'_>, _: Line<'_>, _: &State) {}

    fn end(&mut self, cx: &mut Context<'_>, last: Line<'_>, state: &State) {
        if state.distance() != Distance::Incremental {
            return;
        }
        let dialect = cx.dialect();
        let lowest = |mode| first_code(dialect, Effect::Distance(mode));
        let Some(incremental) = lowest(Distance::Incremental) else {
            return;
        };
        let at = Some(last.index());
        let code = "incremental-not-restored";
        match lowest(Distance::Absolute) {
            Some(absolute) => cx.report(
                at,
                Severity::Warning,
                code,
                format_args!("program ends in {incremental} ({absolute} is never restored)"),
            ),
            None => cx.report(
                at,
                Severity::Warning,
                code,
                format_args!("program ends in {incremental} (no code restores absolute)"),
            ),
        }
    }

    fn done(&self) -> bool {
        true
    }
}

/// The first motion line whose motion is linear or an arc, if no feed word is
/// in effect (N-4.6): an error `feed-missing`. That line decides; the rule is
/// then done. After `F#1` a feed is in effect, though its value is unknown.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{FeedMissing, Lint, Severity};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X1\nG1 X2\nG1 X3 F100\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(FeedMissing::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!((diagnostic.line(), diagnostic.severity()), (Some(1), Severity::Error));
/// assert_eq!(summary.diagnostics().len(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct FeedMissing {
    /// A line so far that changes the state has a feed word, whatever its
    /// value: the state alone does not tell a feed it does not know from none.
    in_effect: bool,
    decided: bool,
}

impl Rule for FeedMissing {
    fn codes(&self) -> &'static [&'static str] {
        &["feed-missing"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
        let Some(feed) = cx.dialect().address(WordRole::Feed) else {
            self.decided = true;
            return;
        };
        let words = cx.words();
        self.in_effect |= words.kind.changes_state() && words.has(feed);
        let feeds = matches!(
            state.motion(),
            Some(Motion::Linear | Motion::ArcClockwise | Motion::ArcCounterClockwise)
        );
        if !state.moves() || !feeds {
            return;
        }
        self.decided = true;
        if !self.in_effect {
            cx.report(
                Some(line.index()),
                Severity::Error,
                "feed-missing",
                format_args!("feed move with no {feed} word in effect"),
            );
        }
    }

    fn done(&self) -> bool {
        self.decided
    }
}

/// A tool word not followed by a code with the effect `tool-change` (in the
/// built-in dialects `M6`) before the next motion line (N-4.7): an info
/// `tool-not-changed` on the line of the tool word. Only when a code of the
/// dialect changes tools.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Lint, ToolNotChanged};
/// use nclex::program::Program;
///
/// let program = Program::new("T1\nG0 X1\nT2 M6\nG0 X2\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(ToolNotChanged::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.line(), Some(0));
/// assert_eq!(diagnostic.message(), "T word without M06 before the next motion");
/// assert_eq!(summary.diagnostics().len(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ToolNotChanged {
    pending: Option<usize>,
    /// No code of the dialect changes tools (N-1.5).
    off: bool,
}

impl Rule for ToolNotChanged {
    fn codes(&self) -> &'static [&'static str] {
        &["tool-not-changed"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
        let dialect = cx.dialect();
        let Some(tool) = dialect.address(WordRole::Tool) else {
            self.off = true;
            return;
        };
        let words = cx.words();
        if words.has_effect(Effect::ToolChange) {
            self.pending = None;
        } else if words.has(tool) {
            self.pending = Some(line.index());
        } else if state.moves() {
            if let Some(pending) = self.pending.take() {
                // Without a code that changes tools, no tool word could be
                // followed by one.
                let Some(change) = first_code(dialect, Effect::ToolChange) else {
                    self.off = true;
                    return;
                };
                cx.report(
                    Some(pending),
                    Severity::Info,
                    "tool-not-changed",
                    format_args!("{tool} word without {change} before the next motion"),
                );
            }
        }
    }

    fn done(&self) -> bool {
        self.off
    }
}

/// A program in which no line has the effect `program-end` (in the built-in
/// dialects `M2`, `M30`), skipped blocks included (N-4.8): a whole-program
/// warning `missing-program-end`, which names the dialect's codes. Only when
/// a code of the dialect ends the program.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Lint, MissingProgramEnd};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X1\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(MissingProgramEnd::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.line(), None);
/// assert_eq!(diagnostic.message(), "no M02 or M30 in the program");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct MissingProgramEnd {
    found: bool,
}

impl Rule for MissingProgramEnd {
    fn codes(&self) -> &'static [&'static str] {
        &["missing-program-end"]
    }

    fn category(&self) -> Category {
        Category::Structure
    }

    fn line(&mut self, cx: &mut Context<'_>, _: Line<'_>, _: &State) {
        self.found |= cx.words().has_effect(Effect::ProgramEnd);
    }

    fn end(&mut self, cx: &mut Context<'_>, _: Line<'_>, _: &State) {
        if self.found {
            return;
        }
        let ends: Vec<CodeName> = codes_of(cx.dialect(), Effect::ProgramEnd).collect();
        if ends.is_empty() {
            return;
        }
        // The last two joined by ` or `, any before them by `, ` (N-4.8).
        let mut list = String::new();
        for (i, code) in ends.iter().enumerate() {
            let before = if i == 0 {
                ""
            } else if i + 1 == ends.len() {
                " or "
            } else {
                ", "
            };
            let _ = write!(list, "{before}{code}");
        }
        cx.report(
            None,
            Severity::Warning,
            "missing-program-end",
            format_args!("no {list} in the program"),
        );
    }

    fn done(&self) -> bool {
        self.found
    }
}

/// A program none of whose header lines contains the dialect's first program
/// delimiter (N-4.9): a whole-program warning `missing-delimiter`. A dialect
/// without delimiters gets none.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Lint, MissingDelimiter};
/// use nclex::program::Program;
///
/// let lint = || Lint::empty().with_rule(MissingDelimiter::default());
/// let program = Program::new("G0 X1\nM30\n", Dialect::fanuc_mill())?;
/// let summary = lint().run(&program);
/// assert_eq!(summary.diagnostics()[0].message(), "program has no % delimiter line");
/// let program = Program::new("%\nG0 X1\nM30\n%\n", Dialect::fanuc_mill())?;
/// assert!(lint().run(&program).diagnostics().is_empty());
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct MissingDelimiter {
    found: bool,
}

impl Rule for MissingDelimiter {
    fn codes(&self) -> &'static [&'static str] {
        &["missing-delimiter"]
    }

    fn category(&self) -> Category {
        Category::Structure
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        self.found = cx
            .dialect()
            .program_delimiters()
            .next()
            .is_none_or(|delimiter| {
                cx.words().kind == LineKind::Header && line.content().contains(delimiter)
            });
    }

    fn end(&mut self, cx: &mut Context<'_>, _: Line<'_>, _: &State) {
        if self.found {
            return;
        }
        if let Some(delimiter) = cx.dialect().program_delimiters().next() {
            cx.report(
                None,
                Severity::Warning,
                "missing-delimiter",
                format_args!("program has no {delimiter} delimiter line"),
            );
        }
    }

    fn done(&self) -> bool {
        self.found
    }
}

/// An arc line whose centre words or radius a control would refuse (N-5.1):
/// at most one error per line, the first that applies of `arc-r-and-ijk`,
/// `arc-no-center`, `arc-r-full-circle`, `arc-r-too-small` and
/// `arc-radius-mismatch`.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{ArcProblems, Lint};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X0 Y0\nG2 X10 Y0 I5.1\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(ArcProblems::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.code(), "arc-radius-mismatch");
/// assert_eq!(
///     diagnostic.message(),
///     "start and end radii differ by 0.2000, more than the tolerance 0.003"
/// );
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ArcProblems {}

impl Rule for ArcProblems {
    fn codes(&self) -> &'static [&'static str] {
        &[
            "arc-r-and-ijk",
            "arc-no-center",
            "arc-r-full-circle",
            "arc-r-too-small",
            "arc-radius-mismatch",
        ]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
        let arc = matches!(
            state.motion(),
            Some(Motion::ArcClockwise | Motion::ArcCounterClockwise)
        );
        if !arc || cx.words().kind != LineKind::Motion {
            return;
        }
        let at = Some(line.index());
        let [u, v, _] = state.plane().axes();
        let words = &cx.words().centre;
        let centre = (words.of_axis(u), words.of_axis(v));
        let has_centre = centre.0.is_some() || centre.1.is_some();
        match (&words.radius, has_centre) {
            (Some(_), true) => {
                let message = "arc gives both R and I/J/K";
                return cx.report(at, Severity::Error, "arc-r-and-ijk", message);
            }
            (None, false) => {
                let message = "arc has neither R nor I/J/K";
                return cx.report(at, Severity::Error, "arc-no-center", message);
            }
            _ => {}
        }
        let (Some(su), Some(sv), Some(eu), Some(ev)) = (
            state.start(u),
            state.start(v),
            state.position(u),
            state.position(v),
        ) else {
            return;
        };
        let (start, end) = ((su, sv), (eu, ev));
        match words.radius {
            Some(Value::Number(_)) if start == end => {
                let message = "R cannot describe a full circle; use I/J/K";
                cx.report(at, Severity::Error, "arc-r-full-circle", message);
            }
            Some(Value::Number(radius)) => {
                let tolerance = cx.dialect().arc_tolerance(state.units());
                if !radius_reaches(start, end, radius, tolerance) {
                    let text = line.tokens().next_word(b'R').map_or("", |word| word.text());
                    cx.report(
                        at,
                        Severity::Error,
                        "arc-r-too-small",
                        format_args!("chord is longer than 2*{text}"),
                    );
                }
            }
            Some(_) => {}
            None => {
                if !cx.wants("arc-radius-mismatch") {
                    return;
                }
                let dialect = cx.dialect();
                let Ok(centre) = centre_from_words(centre, start, dialect) else {
                    return;
                };
                let tolerance = dialect.radius_tolerance(state.units());
                if let Some((units, decimals)) = radius_mismatch(start, end, centre, tolerance) {
                    let unit = 10_u128.pow(u32::from(decimals));
                    cx.report(
                        at,
                        Severity::Error,
                        "arc-radius-mismatch",
                        format_args!(
                            "start and end radii differ by {}.{:0width$}, more than the tolerance {tolerance}",
                            units / unit,
                            units % unit,
                            width = usize::from(decimals),
                        ),
                    );
                }
            }
        }
    }
}

/// A program whose last line's motion mode is a canned cycle (N-4.10): a
/// warning `cycle-without-cancel` on the last line.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{CycleWithoutCancel, Lint};
/// use nclex::program::Program;
///
/// let program = Program::new("G81 X1 Z-2 R1 F100\nX2\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(CycleWithoutCancel::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.line(), Some(1));
/// assert_eq!(diagnostic.message(), "canned cycle G81 is never cancelled by G80");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct CycleWithoutCancel {}

impl Rule for CycleWithoutCancel {
    fn codes(&self) -> &'static [&'static str] {
        &["cycle-without-cancel"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, _: &mut Context<'_>, _: Line<'_>, _: &State) {}

    fn end(&mut self, cx: &mut Context<'_>, last: Line<'_>, state: &State) {
        if let Some(Motion::Cycle(code)) = state.motion() {
            let cycle = CodeName('G', code);
            let at = Some(last.index());
            match first_code(cx.dialect(), Effect::CancelCycle) {
                Some(cancel) => cx.report(
                    at,
                    Severity::Warning,
                    "cycle-without-cancel",
                    format_args!("canned cycle {cycle} is never cancelled by {cancel}"),
                ),
                None => cx.report(
                    at,
                    Severity::Warning,
                    "cycle-without-cancel",
                    format_args!("canned cycle {cycle} is never cancelled (no code cancels it)"),
                ),
            }
        }
    }

    fn done(&self) -> bool {
        true
    }
}

/// Two `G` words of a line whose codes have two different effects of one
/// modal group (N-7.1): a warning `modal-group-conflict` per group, naming its
/// first two such words. `cancel-cycle` conflicts with nothing.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Lint, ModalGroupConflict};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 G1 X1\nG80 G0 Z50\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(ModalGroupConflict::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.message(), "G0 and G1 are both in modal group motion");
/// assert_eq!(summary.diagnostics().len(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ModalGroupConflict {
    effects: GEffects,
}

/// The effects of the `G` codes 0 to 127, as the dialect gives them, once
/// asked. A lint runs under one dialect, so they hold for the whole run.
#[derive(Debug, Clone)]
struct GEffects([Option<Effects>; 128]);

impl Default for GEffects {
    fn default() -> Self {
        Self([None; 128])
    }
}

impl GEffects {
    /// The effects of `G` `code` under `dialect`.
    fn get(&mut self, dialect: &Dialect, code: u16) -> Effects {
        match self.0.get_mut(usize::from(code)) {
            Some(Some(effects)) => *effects,
            Some(slot) => *slot.insert(dialect.effects('G', code)),
            None => dialect.effects('G', code),
        }
    }
}

/// The whole-number code of a `G` word, if it has one that fits a `u16`.
fn g_code(word: &Token<'_>) -> Option<u16> {
    let TokenKind::Word {
        value: Value::Number(code),
        ..
    } = word.kind()
    else {
        return None;
    };
    code.to_i64().and_then(|code| u16::try_from(code).ok())
}

impl ModalGroupConflict {
    /// Whether some two of `codes` have different effects of one group, by
    /// the line's summary; `None` when it keeps too few of them to tell.
    fn conflicts(&mut self, dialect: &Dialect, words: &LineWords<'_>) -> Option<bool> {
        let mut seen: [Option<Effect>; GROUPS] = [None; GROUPS];
        for &(address, _, whole) in words.codes()? {
            let Some(code) = whole
                .filter(|_| address == b'G')
                .and_then(|w| u16::try_from(w).ok())
            else {
                continue;
            };
            for effect in self.effects.get(dialect, code) {
                if effect == Effect::CancelCycle {
                    continue;
                }
                match seen.get_mut(group(effect)) {
                    Some(Some(earlier)) if *earlier != effect => return Some(true),
                    Some(slot) => *slot = Some(effect),
                    None => {}
                }
            }
        }
        Some(false)
    }
}

impl Rule for ModalGroupConflict {
    fn codes(&self) -> &'static [&'static str] {
        &["modal-group-conflict"]
    }

    fn category(&self) -> Category {
        Category::Structure
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        if !cx.words().has_several('G') {
            return;
        }
        let dialect = cx.dialect();
        // Most lines are settled by their summary; the words are read again
        // only to name a conflict.
        if self.conflicts(dialect, cx.words()) == Some(false) {
            return;
        }
        // Per group: the first word with an effect in it, and that effect.
        let mut first: [Option<(&str, Effect)>; GROUPS] = [None; GROUPS];
        let mut reported = [false; GROUPS];
        let mut words = line.tokens();
        while let Some(word) = words.next_word(b'G') {
            let Some(code) = g_code(&word) else {
                continue;
            };
            for effect in self.effects.get(dialect, code) {
                if effect == Effect::CancelCycle {
                    continue;
                }
                let index = group(effect);
                let (Some(slot), Some(done)) = (first.get_mut(index), reported.get_mut(index))
                else {
                    continue;
                };
                match *slot {
                    None => *slot = Some((word.text(), effect)),
                    Some((earlier, seen)) if seen != effect && !*done => {
                        *done = true;
                        let name = GROUP_NAMES.get(index).copied().unwrap_or_default();
                        cx.report(
                            Some(line.index()),
                            Severity::Warning,
                            "modal-group-conflict",
                            format_args!(
                                "{earlier} and {} are both in modal group {name}",
                                word.text()
                            ),
                        );
                    }
                    Some(_) => {}
                }
            }
        }
    }
}

/// A line with an axis word and two `G` words, one with a motion other than
/// rapid and another with an effect of the axis-words group, such as a
/// reference return (N-7.2): both take the axis words, and controls differ in
/// which code takes them. A warning `axis-words-conflict`, once per line.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{AxisWordsConflict, Lint};
/// use nclex::program::Program;
///
/// let program = Program::new("G1 G28 Z0\nG91 G0 G28 Z0\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(AxisWordsConflict::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.message(), "G1 and G28 both take the axis words");
/// assert_eq!(summary.diagnostics().len(), 1);
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct AxisWordsConflict {
    effects: GEffects,
}

/// What a `G` code takes the axis words for: a motion other than rapid, an
/// effect of the axis-words group.
fn takes_axes(effects: Effects) -> (bool, bool) {
    effects
        .iter()
        .fold((false, false), |(motion, other), effect| {
            (
                motion || matches!(effect, Effect::Motion(m) if m != Motion::Rapid),
                other || group(effect) == AXIS_WORDS,
            )
        })
}

impl AxisWordsConflict {
    /// Whether the line's summary shows a pair; `None` when it keeps too few
    /// codes to tell.
    fn pairs(&mut self, dialect: &Dialect, words: &LineWords<'_>) -> Option<bool> {
        let (mut motion, mut back) = (false, false);
        for &(address, _, whole) in words.codes()? {
            let Some(code) = whole
                .filter(|_| address == b'G')
                .and_then(|w| u16::try_from(w).ok())
            else {
                continue;
            };
            let (m, b) = takes_axes(self.effects.get(dialect, code));
            if (m && back) || (b && motion) {
                return Some(true);
            }
            motion |= m;
            back |= b;
        }
        Some(false)
    }
}

impl Rule for AxisWordsConflict {
    fn codes(&self) -> &'static [&'static str] {
        &["axis-words-conflict"]
    }

    fn category(&self) -> Category {
        Category::Structure
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        let dialect = cx.dialect();
        let summary = cx.words();
        let has_axis_word = dialect.axes().any(|axis| summary.has(axis))
            || dialect
                .incremental_addresses()
                .any(|(_, address)| summary.has(address));
        if !summary.has_several('G') || !has_axis_word {
            return;
        }
        if self.pairs(dialect, summary) == Some(false) {
            return;
        }
        // The first word with a motion, and the first of the axis-words group.
        let (mut motion, mut back): (Option<&str>, Option<&str>) = (None, None);
        let mut words = line.tokens();
        while let Some(word) = words.next_word(b'G') {
            let Some(code) = g_code(&word) else {
                continue;
            };
            let (m, b) = takes_axes(self.effects.get(dialect, code));
            let earlier = if m { back } else { None }.or(if b { motion } else { None });
            if let Some(earlier) = earlier {
                cx.report(
                    Some(line.index()),
                    Severity::Warning,
                    "axis-words-conflict",
                    format_args!("{earlier} and {} both take the axis words", word.text()),
                );
                return;
            }
            if m {
                motion = motion.or(Some(word.text()));
            }
            if b {
                back = back.or(Some(word.text()));
            }
        }
    }
}

/// A text quoted as Python's `repr` quotes a string (N-3.1), escaping only
/// control characters (N-6.6).
struct Repr<'a>(&'a str);

impl fmt::Display for Repr<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let quote = if self.0.contains('\'') && !self.0.contains('"') {
            '"'
        } else {
            '\''
        };
        f.write_char(quote)?;
        for c in self.0.chars() {
            match c {
                '\\' => f.write_str("\\\\")?,
                '\n' => f.write_str("\\n")?,
                '\r' => f.write_str("\\r")?,
                '\t' => f.write_str("\\t")?,
                _ if c == quote => {
                    f.write_char('\\')?;
                    f.write_char(c)?;
                }
                _ if c.is_control() => {
                    let code = u32::from(c);
                    if code < 0x100 {
                        write!(f, "\\x{code:02x}")?;
                    } else {
                        write!(f, "\\u{code:04x}")?;
                    }
                }
                _ => f.write_char(c)?,
            }
        }
        f.write_char(quote)
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString as _;

    use super::Repr;

    #[test]
    fn repr_quotes_as_python() {
        for (text, quoted) in [
            ("@", "'@'"),
            ("'", "\"'\""),
            ("\"", "'\"'"),
            ("'\"", "'\\'\"'"),
            ("\\", "'\\\\'"),
            ("\t\n\r", "'\\t\\n\\r'"),
            ("\u{1}\u{7f}\u{85}", "'\\x01\\x7f\\x85'"),
            ("é\u{a0}€", "'é\u{a0}€'"),
        ] {
            assert_eq!(Repr(text).to_string(), quoted, "{text:?}");
        }
    }
}

/// An arc line with centre words whose centre is its start or end point, and
/// whose radii agree within the radius tolerance (N-7.3): an arc of zero
/// radius, which [`ArcProblems`] lets through. A warning `arc-zero-radius`.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Lint, ZeroRadiusArc};
/// use nclex::program::Program;
///
/// let program = Program::new("G0 X10 Y0\nG2 X10 Y0 I0 J0\n", Dialect::fanuc_mill())?;
/// let summary = Lint::empty().with_rule(ZeroRadiusArc::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.line(), Some(1));
/// assert_eq!(diagnostic.code(), "arc-zero-radius");
/// assert_eq!(diagnostic.message(), "arc has zero radius");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ZeroRadiusArc {}

impl Rule for ZeroRadiusArc {
    fn codes(&self) -> &'static [&'static str] {
        &["arc-zero-radius"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
        let arc = matches!(
            state.motion(),
            Some(Motion::ArcClockwise | Motion::ArcCounterClockwise)
        );
        if !arc || cx.words().kind != LineKind::Motion {
            return;
        }
        let [u, v, _] = state.plane().axes();
        let words = &cx.words().centre;
        let centre = (words.of_axis(u), words.of_axis(v));
        if words.radius.is_some() || (centre.0.is_none() && centre.1.is_none()) {
            return;
        }
        let (Some(su), Some(sv), Some(eu), Some(ev)) = (
            state.start(u),
            state.start(v),
            state.position(u),
            state.position(v),
        ) else {
            return;
        };
        let (start, end) = ((su, sv), (eu, ev));
        let dialect = cx.dialect();
        let Ok(centre) = centre_from_words(centre, start, dialect) else {
            return;
        };
        if centre != start && centre != end {
            return;
        }
        let tolerance = dialect.radius_tolerance(state.units());
        if radius_mismatch(start, end, centre, tolerance).is_none() {
            let message = "arc has zero radius";
            cx.report(
                Some(line.index()),
                Severity::Warning,
                "arc-zero-radius",
                message,
            );
        }
    }
}

/// A line with more `M` words than the dialect allows in a block (N-7.4,
/// D-1.5), whatever their values: the control refuses it. An error
/// `too-many-m-codes`; a dialect with no limit judges no line.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{Lint, TooManyMCodes};
/// use nclex::program::Program;
///
/// let program = Program::new("M3 M8 M7 M9 M5\n", Dialect::generic_iso())?;
/// let summary = Lint::empty().with_rule(TooManyMCodes::default()).run(&program);
/// let diagnostic = &summary.diagnostics()[0];
/// assert_eq!(diagnostic.code(), "too-many-m-codes");
/// assert_eq!(diagnostic.message(), "5 M codes in a block; generic-iso allows at most 4");
/// # Ok::<(), nclex::program::ProgramError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct TooManyMCodes {}

impl Rule for TooManyMCodes {
    fn codes(&self) -> &'static [&'static str] {
        &["too-many-m-codes"]
    }

    fn category(&self) -> Category {
        Category::Structure
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        let dialect = cx.dialect();
        let Some(limit) = dialect.max_m_codes() else {
            return;
        };
        let counted = cx.words().count('M');
        if counted <= limit.get() {
            return;
        }
        let count = if counted == u8::MAX {
            // The summary stops counting at 255: count the words themselves.
            let mut words = line.tokens();
            let mut count = 0_usize;
            while words.next_word(b'M').is_some() {
                count += 1;
            }
            count
        } else {
            usize::from(counted)
        };
        cx.report(
            Some(line.index()),
            Severity::Error,
            "too-many-m-codes",
            format_args!(
                "{count} M codes in a block; {} allows at most {limit}",
                dialect.name()
            ),
        );
    }
}

/// Each word on an address of the dialect's implied point (N-7.5, D-1.6)
/// whose value is a number other than zero written without a decimal point:
/// the control reads it in least input increments. A warning
/// `number-without-point` per word; a dialect that names no address judges
/// no word.
///
/// ```
/// use nclex::dialect::Dialect;
/// use nclex::lint::{ImpliedPoint, Lint};
/// use nclex::program::Program;
///
/// let dialect = Dialect::new("fanuc-shop")?.with_implied_point(['X', 'Y', 'Z'])?;
/// let program = Program::new("G0 X10 Y2.5 Z0\n", dialect)?;
/// let summary = Lint::empty().with_rule(ImpliedPoint::default()).run(&program);
/// assert_eq!(summary.diagnostics().len(), 1);
/// assert_eq!(
///     summary.diagnostics()[0].message(),
///     "X10 has no decimal point: fanuc-shop reads it in least input increments"
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ImpliedPoint {}

impl Rule for ImpliedPoint {
    fn codes(&self) -> &'static [&'static str] {
        &["number-without-point"]
    }

    fn category(&self) -> Category {
        Category::Syntax
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, _: &State) {
        let dialect = cx.dialect();
        let block = dialect.block_address();
        // The named addresses that the line has words of, block numbers aside.
        let words = cx.words();
        let named = dialect
            .implied_point()
            .filter(|&address| address != block && words.has(address))
            .filter_map(letter)
            .fold(0_u32, |set, index| set | 1 << index);
        if named == 0 {
            return;
        }
        for token in line.tokens() {
            let TokenKind::Word {
                address,
                value: Value::Number(number),
            } = token.kind()
            else {
                continue;
            };
            let is_named = letter(address).is_some_and(|index| named & 1 << index != 0);
            if !is_named || number.mantissa() == 0 || token.text().contains('.') {
                continue;
            }
            cx.report(
                Some(line.index()),
                Severity::Warning,
                "number-without-point",
                format_args!(
                    "{} has no decimal point: {} reads it in least input increments",
                    token.text(),
                    dialect.name()
                ),
            );
        }
    }
}

/// The first code that unclamps each letter, bit `i`'s letter `A + i` at `i`.
fn first_unclamps(dialect: &Dialect) -> [Option<CodeName>; 26] {
    let mut unclamps = [None; 26];
    for (address, code, entry) in dialect.codes() {
        let code = code.to_i64().and_then(|code| u16::try_from(code).ok());
        let Some(code) = code else { continue };
        if !entry.effects().contains(Effect::AxisClamp(false)) {
            continue;
        }
        for axis in entry.clamp_axes() {
            if let Some(first) = letter(axis).and_then(|i| unclamps.get_mut(i)) {
                first.get_or_insert(CodeName(address, code));
            }
        }
    }
    unclamps
}

/// The letters in the order of [`Dialect::axes`](crate::dialect::Dialect::axes):
/// `X Y Z A B C U V W`, then alphabetically.
const AXIS_ORDER: &[u8; 26] = b"XYZABCUVWDEFGHIJKLMNOPQRST";

/// A motion line that moves an axis clamped both in the state of the line
/// before it and in its own (N-7.6, M-2.9): a warning `clamped-axis-moves` per
/// axis, in the order of the dialect's axes, which names the first code that
/// unclamps it. A line moves an axis when its position is known at the start
/// and the end of the line and they differ, or known at one of them only.
/// Only when a code of the dialect clamps (N-1.5); every clamp is unknown at
/// the start of a program.
///
/// ```
/// use nclex::dialect::{Code, Dialect};
/// use nclex::lint::{ClampedAxisMoves, Lint};
/// use nclex::modal::Effect;
/// use nclex::program::Program;
///
/// let clamp = |on| Code::new().with_effect(Effect::AxisClamp(on))?.with_clamp_axes(['B']);
/// let shop = Dialect::fanuc_mill()
///     .with_code('M', "10".parse()?, clamp(true)?)?
///     .with_code('M', "11".parse()?, clamp(false)?)?;
/// let program = Program::new("G0 B0\nM10\nG0 B45.\nM11\nG0 B90.\n", shop)?;
/// let summary = Lint::empty().with_rule(ClampedAxisMoves::default()).run(&program);
/// assert_eq!(summary.diagnostics().len(), 1);
/// assert_eq!(summary.diagnostics()[0].message(), "B moves while clamped; M11 unclamps it");
/// assert_eq!(summary.warnings(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ClampedAxisMoves {
    /// The axes clamped in the state of the line before, bit `i` for the
    /// letter `A + i`.
    before: u32,
    /// The first code that unclamps each letter, once the dialect is read.
    unclamps: Option<[Option<CodeName>; 26]>,
    /// No code of the dialect clamps (N-1.5).
    off: bool,
}

impl Rule for ClampedAxisMoves {
    fn codes(&self) -> &'static [&'static str] {
        &["clamped-axis-moves"]
    }

    fn category(&self) -> Category {
        Category::Modal
    }

    fn line(&mut self, cx: &mut Context<'_>, line: Line<'_>, state: &State) {
        let dialect = cx.dialect();
        let unclamps = if let Some(unclamps) = self.unclamps {
            unclamps
        } else {
            self.off = first_code(dialect, Effect::AxisClamp(true)).is_none();
            *self.unclamps.insert(first_unclamps(dialect))
        };
        if self.off {
            return;
        }
        let now = state.clamped_slots();
        let clamped = core::mem::replace(&mut self.before, now) & now;
        if clamped == 0 || !state.moves() {
            return;
        }
        let moved = state.moved_of(clamped);
        for (index, axis) in AXIS_ORDER.iter().filter_map(|&axis| {
            let index = letter(char::from(axis))?;
            (moved & 1 << index != 0).then_some((index, char::from(axis)))
        }) {
            match unclamps.get(index).copied().flatten() {
                Some(code) => cx.report(
                    Some(line.index()),
                    Severity::Warning,
                    "clamped-axis-moves",
                    format_args!("{axis} moves while clamped; {code} unclamps it"),
                ),
                None => cx.report(
                    Some(line.index()),
                    Severity::Warning,
                    "clamped-axis-moves",
                    format_args!("{axis} moves while clamped (no code unclamps it)"),
                ),
            }
        }
    }

    fn done(&self) -> bool {
        self.off
    }
}
