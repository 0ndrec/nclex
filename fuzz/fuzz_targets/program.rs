//! Edits never panic, and after any sequence of them the program is the one a
//! fresh build of its source gives (P-5.1–P-5.6); a refused edit changes
//! nothing. Queries over the result never panic. Positions go to offsets and
//! back, and the token at an offset contains it (P-6). A state index told of
//! every edit gives the states of a fresh walk, scales included (M-3.3).
//!
//! Input: a dialect byte, a 2-byte source length and the source, then edits of
//! five bytes each (start 2 bytes, length, text length, by lines or by bytes)
//! followed by their text. Text that is not UTF-8 is decoded lossily.
#![no_main]

use libfuzzer_sys::fuzz_target;
use nclex::dialect::Dialect;
use nclex::program::{ColumnUnit, Program};
use nclex::query::{Query, motion_mode_lines, tool_changes};
use nclex::state::{StateIndex, states};

/// Splits `n` bytes off the front of `data`, or what is left.
fn take<'a>(data: &mut &'a [u8], n: usize) -> &'a [u8] {
    let (head, tail) = data.split_at(n.min(data.len()));
    *data = tail;
    head
}

/// Asserts that two programs have the same source, lines, tokens and facts.
fn assert_same(edited: &Program, fresh: &Program) {
    assert_eq!(edited.source(), fresh.source());
    assert_eq!(edited.line_count(), fresh.line_count());
    assert_eq!(edited.token_count(), fresh.token_count());
    for (a, b) in edited.lines().zip(fresh.lines()) {
        assert_eq!(a.span(), b.span());
        assert_eq!(a.content(), b.content());
        assert_eq!(a.terminator(), b.terminator());
        assert!(a.tokens().eq(b.tokens()));
        assert_eq!(a.facts(), b.facts());
    }
}

fuzz_target!(|data: &[u8]| {
    let mut data = data;
    let dialect = match take(&mut data, 1).first() {
        Some(byte) if byte % 2 == 1 => Dialect::siemens_iso(),
        _ => Dialect::fanuc_mill(),
    };
    let length = match take(&mut data, 2) {
        [low, high] => usize::from(u16::from_le_bytes([*low, *high])),
        _ => 0,
    };
    let source = String::from_utf8_lossy(take(&mut data, length)).into_owned();
    let mut program = Program::new(source, dialect.clone()).unwrap();
    let mut index = StateIndex::with_stride(std::num::NonZeroUsize::new(3).unwrap());

    while let [low, high, span, text_len, by_lines, ..] = *data {
        data = &data[5..];
        let text = String::from_utf8_lossy(take(&mut data, usize::from(text_len))).into_owned();
        let start = usize::from(u16::from_le_bytes([low, high]));
        let range = start..start + usize::from(span);
        let before = program.clone();
        let result = if by_lines % 2 == 1 {
            program.replace_lines(range, &text)
        } else {
            program.replace(range, &text)
        };
        match result {
            Ok(change) => {
                index.update(&change);
                let (old, new) = (change.old_lines(), change.new_lines());
                assert_eq!(old.start, new.start);
                assert_eq!(
                    before.line_count() - old.len() + new.len(),
                    program.line_count()
                );
                // Lines before the change are untouched.
                for (a, b) in before.lines_in(0..old.start).zip(program.lines()) {
                    assert_eq!(a.text(), b.text());
                }
            }
            Err(_) => assert_same(&program, &before),
        }
        let fresh = Program::new(program.source(), dialect.clone()).unwrap();
        assert_same(&program, &fresh);
        // Queries finish without panicking, whatever the text.
        let found = Query::text(text.as_str()).find(program.lines()).count();
        let found = found + Query::word('G').find(program.lines()).count();
        let found = found + tool_changes(program.lines(), 'T').count();
        let found = found + motion_mode_lines(program.lines()).count();
        assert!(found <= 4 * program.source().len() + 4);

        // Positions and the token at an offset, at a few offsets.
        let len = program.source().len();
        for offset in (0..=len + 1).step_by(len / 8 + 1) {
            for unit in [ColumnUnit::Bytes, ColumnUnit::Chars, ColumnUnit::Utf16] {
                if let Some(position) = program.position(offset, unit) {
                    assert_eq!(program.offset(position, unit), Some(offset));
                }
            }
            if let Some((line, token)) = program.token_at(offset) {
                assert!(line.source_span(token.span()).contains(&offset));
            }
        }

        // The index, at the edited line, the middle and the last line.
        let count = program.line_count();
        let edited = start.min(count - 1);
        for line in [edited, count / 2, count - 1] {
            let fresh = states(&program).nth(line).map(|(_, state)| state);
            let state = index.state_at(&program, line);
            assert_eq!(format!("{state:?}"), format!("{fresh:?}"));
        }
    }
});
