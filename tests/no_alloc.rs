//! Lexing allocates nothing (goal G6): lines and tokens borrow the source.
#![allow(
    unsafe_code,
    reason = "a counting global allocator needs `unsafe impl`"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use nclex::dialect::Dialect;
use nclex::lex::{facts, tokens};
use nclex::text::lines;

/// The system allocator, counting allocations.
struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller upholds `GlobalAlloc::dealloc`'s contract.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn lexing_a_program_allocates_nothing() {
    let program = include_str!("../corpus/macro_b.nc").repeat(20)
        + include_str!("../corpus/endings.nc")
        + include_str!("../corpus/5axis_ac.nc");
    let dialects = [Dialect::fanuc_mill(), Dialect::siemens_iso()];

    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let mut count = 0;
    for dialect in &dialects {
        for line in lines(&program) {
            for token in tokens(line.content(), dialect) {
                count += token.text().len();
                count += usize::from(token.diagnostic().is_some());
            }
            let facts = facts(line.content(), dialect);
            count += usize::from(facts.is_skipped()) + facts.kind().as_str().len();
        }
    }
    let allocations = ALLOCATIONS.load(Ordering::Relaxed) - before;

    assert!(count > program.len());
    assert_eq!(allocations, 0);
}
