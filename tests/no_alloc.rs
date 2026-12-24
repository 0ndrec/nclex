//! Lexing and reading a program allocate nothing (goal G6, P-4.4): lines and
//! tokens borrow the source.
//!
//! Only the test's own thread is counted: the test harness and the runtime may
//! allocate on other threads meanwhile (seen on macOS), and those allocations
//! are not nclex's.
#![allow(
    unsafe_code,
    reason = "a counting global allocator needs `unsafe impl`"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use nclex::dialect::Dialect;
use nclex::lex::{facts, tokens};
use nclex::text::lines;

/// The system allocator, counting the allocations of the threads that ask for
/// it.
struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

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

// SAFETY: every call is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if counted() {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        }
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
    COUNTED.set(true);
    // The counter sees this thread, so a count of 0 below is not vacuous.
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    drop(std::hint::black_box(Box::new(0_u64)));
    assert_eq!(ALLOCATIONS.load(Ordering::Relaxed) - before, 1);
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

    // In the same test: the counter is global, so no other test may run
    // meanwhile.
    reading_a_program_allocates_nothing();
    streaming_allocates_nothing_after_the_longest_line();
    statistics_allocate_only_their_entries();
}

/// T-2.5: statistics keep one entry per code and per tool, so lines whose
/// codes and tools they already hold allocate nothing; T-3.5: motion
/// statistics allocate nothing.
fn statistics_allocate_only_their_entries() {
    let source = include_str!("../corpus/macro_b.nc").repeat(20);
    let program = nclex::program::Program::new(source, Dialect::fanuc_mill()).unwrap();
    let mut stats = nclex::stats::statistics(program.lines());
    assert!(!stats.codes().is_empty());

    let before = ALLOCATIONS.load(Ordering::Relaxed);
    for line in program.lines() {
        stats.add(line);
    }
    let allocations = ALLOCATIONS.load(Ordering::Relaxed) - before;
    assert_eq!(stats.lines(), 2 * program.line_count());
    assert_eq!(allocations, 0);

    #[cfg(feature = "state")]
    {
        let source = include_str!("../corpus/pocket.nc").repeat(20);
        let program = nclex::program::Program::new(source, Dialect::fanuc_mill()).unwrap();
        let mut motion = nclex::stats::MotionStatistics::new(3);
        let before = ALLOCATIONS.load(Ordering::Relaxed);
        for (line, state) in nclex::state::states(&program) {
            motion.add(line, &state);
        }
        let allocations = ALLOCATIONS.load(Ordering::Relaxed) - before;
        assert!(motion.path().measured() > 0);
        assert_eq!(allocations, 0);
    }
}

/// One query of each kind.
fn queries() -> Vec<nclex::query::Query> {
    use nclex::query::Query;
    vec![
        Query::text("x1"),
        Query::text("#1").case_sensitive(true).in_comments(true),
        Query::word('G').min("1".parse().unwrap()),
        Query::code("M30").unwrap(),
    ]
}

/// R-4.1: once its buffer holds the longest line, a reader allocates nothing.
fn streaming_allocates_nothing_after_the_longest_line() {
    let longest = format!("({})\r\n", "LONG ".repeat(40));
    let text = longest + &include_str!("../corpus/macro_b.nc").repeat(20);
    let mut reader = nclex::stream::Reader::new(
        std::io::BufReader::with_capacity(64, text.as_bytes()),
        Dialect::fanuc_mill(),
    );
    let first = reader.next_line().unwrap().unwrap().text().len();

    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let mut count = first;
    while let Some(line) = reader.next_line() {
        let line = line.unwrap();
        count += line.text().len() + line.tokens().count() + usize::from(line.facts().is_skipped());
    }
    let allocations = ALLOCATIONS.load(Ordering::Relaxed) - before;

    assert!(count > text.len());
    assert_eq!(allocations, 0);
}

fn reading_a_program_allocates_nothing() {
    let source = include_str!("../corpus/macro_b.nc").repeat(20);
    let program = nclex::program::Program::new(source, Dialect::fanuc_mill()).unwrap();

    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let mut count = 0;
    for line in program.lines() {
        for token in line.tokens() {
            count += token.text().len();
        }
        count += usize::from(line.facts().is_skipped());
    }
    for offset in (0..program.source().len()).step_by(97) {
        count += program.line_at(offset).map_or(0, |line| line.index());
    }
    let reading = ALLOCATIONS.load(Ordering::Relaxed) - before;

    let queries = queries();
    let built = ALLOCATIONS.load(Ordering::Relaxed);
    // S-4.1: queries allocate nothing per line or per match.
    let mut found = 0;
    for query in &queries {
        found += query
            .find(program.lines())
            .map(|m| m.text().len())
            .sum::<usize>();
    }
    found += nclex::query::tool_changes(program.lines(), 'T').count();
    found += nclex::query::tool_loads(program.lines()).count();
    found += nclex::query::motion_mode_lines(program.lines()).count();
    found += nclex::query::block(program.lines(), 1000).map_or(0, |line| line.index());
    let searching = ALLOCATIONS.load(Ordering::Relaxed) - built;
    assert!(found > 0);
    assert_eq!(searching, 0);
    let allocations = reading;

    assert!(count > 0);
    assert_eq!(allocations, 0);
}
