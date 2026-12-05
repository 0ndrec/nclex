//! A program fits the memory budget of goal G6 (program specification, P-4.2):
//! source size + 8 bytes per line + 24 bytes per token + a constant; and its
//! layout uses exactly 8 bytes per line, 8 per token and 8 more per word
//! (P-4.3).
//!
//! The only test in this binary, so that no other test allocates meanwhile.
#![allow(
    unsafe_code,
    reason = "a counting global allocator needs `unsafe impl`"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};

use nclex::dialect::Dialect;
use nclex::lex::TokenKind;
use nclex::program::Program;

/// The system allocator, counting the bytes in use.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: the caller upholds `GlobalAlloc::dealloc`'s contract.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Numbered three-axis moves with a comment now and then, and the corpus.
fn program_text() -> String {
    let mut text = String::from("%\nO1000 (MEMORY)\n");
    for n in 1..=20_000_u32 {
        write!(
            text,
            "N{n} G01 X{}.{:03} Y-{}.5 Z2.",
            n % 97,
            n % 1000,
            n % 13
        )
        .unwrap();
        if n % 40 == 0 {
            text.push_str(" (PASS)");
        }
        text.push_str("\r\n");
    }
    text.push_str(include_str!("../corpus/macro_b.nc"));
    text.push_str(include_str!("../corpus/endings.nc"));
    text
}

#[test]
fn a_program_fits_the_memory_budget() {
    let dialect = Dialect::fanuc_mill();
    let before = LIVE.load(Ordering::Relaxed);

    let source = program_text();
    let len = source.len();
    let program = Program::new(source, dialect).unwrap();

    let used = LIVE.load(Ordering::Relaxed) - before;
    let (lines, tokens) = (program.line_count(), program.token_count());
    assert!(tokens > 150_000, "{tokens}");
    let budget = len + 8 * lines + 24 * tokens + 1024;
    assert!(
        used <= budget,
        "{used} bytes for {len} bytes of source, {lines} lines and {tokens} tokens; budget {budget}"
    );
    // Counting the words allocates nothing.
    let words = program
        .lines()
        .flat_map(|line| line.tokens())
        .filter(|token| matches!(token.kind(), TokenKind::Word { .. }))
        .count();
    // The entry for the end of the last line makes the 8 extra bytes.
    let layout = len + 8 * (lines + 1) + 8 * tokens + 8 * words;
    assert_eq!(
        used, layout,
        "{lines} lines, {tokens} tokens, {words} words"
    );

    // After edits, `shrink_to_fit` restores the exact layout.
    let mut program = program;
    program
        .replace_lines(100..100, "N1 G1 X1. Y2. (EDIT)\r\n")
        .unwrap();
    program.replace_lines(5000..5100, "").unwrap();
    program.shrink_to_fit();
    let used = LIVE.load(Ordering::Relaxed) - before;
    let (len, lines, tokens) = (
        program.source().len(),
        program.line_count(),
        program.token_count(),
    );
    let words = program
        .lines()
        .flat_map(|line| line.tokens())
        .filter(|token| matches!(token.kind(), TokenKind::Word { .. }))
        .count();
    assert_eq!(used, len + 8 * (lines + 1) + 8 * tokens + 8 * words);
}
