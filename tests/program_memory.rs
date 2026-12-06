//! A program fits the memory budget of goal G6 (program specification, P-4.2):
//! source size + 8 bytes per line + 24 bytes per token + a constant; and its
//! layout uses exactly 8 bytes per line, 8 per token and 8 more per word
//! (P-4.3).
//!
//! The only test in this binary. Only the test's own thread is counted: the
//! test harness and the runtime may allocate on other threads meanwhile (seen
//! on macOS), and those bytes are not the program's.
#![allow(
    unsafe_code,
    reason = "a counting global allocator needs `unsafe impl`"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicIsize, Ordering};

use nclex::dialect::Dialect;
use nclex::lex::TokenKind;
use nclex::program::Program;

/// The system allocator, counting the bytes in use on the threads that ask
/// for it.
struct Counting;

/// Bytes allocated minus bytes freed by counted threads; signed, since a
/// counted thread may free what it allocated before it was counted.
static LIVE: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    /// Whether this thread's allocations are counted. A `const` `Cell` of a
    /// `bool` needs no allocation and no destructor, so the allocator can read
    /// it at any time.
    static COUNTED: Cell<bool> = const { Cell::new(false) };
}

/// Whether the current thread is counted; false while its locals are torn down.
fn counted() -> bool {
    COUNTED.try_with(Cell::get).unwrap_or(false)
}

/// The bytes in use, as counted so far.
fn live() -> isize {
    LIVE.load(Ordering::Relaxed)
}

/// A layout's size, as a signed count.
fn size(layout: Layout) -> isize {
    isize::try_from(layout.size()).unwrap_or(isize::MAX)
}

// SAFETY: every call is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if counted() {
            LIVE.fetch_add(size(layout), Ordering::Relaxed);
        }
        // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if counted() {
            LIVE.fetch_sub(size(layout), Ordering::Relaxed);
        }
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
    COUNTED.with(|counted| counted.set(true));
    let used_since = |before: isize| usize::try_from(live() - before).unwrap();
    let dialect = Dialect::fanuc_mill();
    let before = live();

    let source = program_text();
    let len = source.len();
    let program = Program::new(source, dialect).unwrap();

    let used = used_since(before);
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
    let used = used_since(before);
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
