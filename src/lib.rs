//! Lossless, dialect-aware lexing of CNC programs (G-code, ISO 6983).
//!
//! - **Lossless.** Every byte of the input belongs to exactly one token; joining
//!   the tokens and line terminators gives the input back, byte for byte.
//! - **Exact numbers.** Values are fixed-point [`Decimal`](number::Decimal)s, never
//!   floating point; each token keeps its written text (`X010.500`).
//! - **Dialects are data.** Comment syntax, block skip, program delimiters,
//!   block numbers and axes come from a [`Dialect`](dialect::Dialect) value,
//!   with built-in dialects for common controls.
//! - **Never fails.** Any input produces tokens; problems are reported as
//!   [`Diagnostic`](lex::Diagnostic)s with stable codes and byte spans.
//! - **No allocation.** Lines and tokens borrow the source.
//!
//! # Example
//!
//! ```
//! use nclex::dialect::Dialect;
//! use nclex::lex::{tokens, TokenKind};
//! use nclex::text::lines;
//!
//! let dialect = Dialect::fanuc_mill();
//! let program = "N10 G0 X1 (rapid)\r\nN20 G1 X2 F300\r\n";
//!
//! let words: usize = lines(program)
//!     .map(|line| {
//!         tokens(line.content(), &dialect)
//!             .filter(|t| matches!(t.kind(), TokenKind::Word { .. }))
//!             .count()
//!     })
//!     .sum();
//! assert_eq!(words, 7);
//! ```
//!
//! # Modules
//!
//! - [`text`]: splitting a program into lines, keeping their terminators, and
//!   decoding files.
//! - [`lex`]: the tokens of one line, their diagnostics, and the line's facts:
//!   kind (motion, comment, …), block number and block skip.
//! - [`program`]: a whole program in one buffer, with its lines and tokens,
//!   and positions in it as editors count them.
//! - [`query`]: finding text, words, codes, tool changes, motion modes,
//!   blocks and the starts of programs in a program.
//! - [`stream`]: reading a program line by line from any `BufRead`.
//! - [`stats`]: statistics of a program in one pass: lines by kind and by
//!   terminator, codes, tools, feeds and speeds; with feature `state`, the
//!   extent of each axis and the path lengths.
//! - `state` (feature `state`): the modal state of a program at every line.
//! - `path` (feature `state`): the length of every motion line, and of the path.
//! - `lint` (feature `lint`): what a control would refuse in a program, or
//!   what is probably a mistake.
//! - [`number`]: exact fixed-point decimals.
//! - [`dialect`]: controller dialects.
//! - [`modal`]: what G and M codes do: motion modes, planes, distance mode and
//!   the other modal values a dialect maps codes to.
//!
//! The behaviour is defined by the [lexical specification]. See also the
//! [goals] and the [roadmap].
//!
//! [goals]: https://github.com/0ndrec/nclex/blob/main/docs/goals.md
//! [roadmap]: https://github.com/0ndrec/nclex/blob/main/docs/roadmap.md
//! [lexical specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/lexical.md
#![forbid(unsafe_code)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

pub mod dialect;
pub mod lex;
#[cfg(feature = "lint")]
#[cfg_attr(docsrs, doc(cfg(feature = "lint")))]
pub mod lint;
pub mod modal;
pub mod number;
#[cfg(feature = "state")]
#[cfg_attr(docsrs, doc(cfg(feature = "state")))]
pub mod path;
pub mod program;
pub mod query;
#[cfg(feature = "state")]
#[cfg_attr(docsrs, doc(cfg(feature = "state")))]
pub mod state;
pub mod stats;
pub mod stream;
pub mod text;

// The README example runs as a doctest.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

// So do the examples of the dialect guide.
#[cfg(doctest)]
#[doc = include_str!("../docs/dialects.md")]
struct DialectGuideDoctests;
