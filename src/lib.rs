//! Lossless, dialect-aware lexing of CNC programs (G-code, ISO 6983).
//!
//! **This crate is in development and has no public API yet.** The first release,
//! 0.1.0, will provide:
//!
//! - **Lossless lexing.** Every byte of the input belongs to exactly one token;
//!   joining the tokens gives the input back, line endings included.
//! - **Exact numbers.** Values are fixed-point decimals that keep their written
//!   form: `X010.500` stays `X010.500`.
//! - **Dialects as data.** Comment syntax, block skip, block numbers and the other
//!   controller differences are described by a [dialect] value, with built-in
//!   dialects for common controls.
//! - **No failures on content.** Any input produces tokens; problems are reported
//!   as diagnostics with stable codes and byte spans.
//!
//! See the [goals], the [roadmap] and the [lexical specification] for details.
//!
//! [dialect]: https://github.com/0ndrec/nclex/blob/main/docs/goals.md#g4--dialects-are-data
//! [goals]: https://github.com/0ndrec/nclex/blob/main/docs/goals.md
//! [roadmap]: https://github.com/0ndrec/nclex/blob/main/docs/roadmap.md
//! [lexical specification]: https://github.com/0ndrec/nclex/blob/main/docs/spec/lexical.md
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

pub mod dialect;
pub mod lex;
pub mod number;
pub mod text;
