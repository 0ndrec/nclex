//! Helpers shared by the integration tests.

use nclex::lex::{Token, TokenKind, Value};

/// A token in the notation of the lexical specification, section 8:
/// `Word(address,value,"text")` or `Kind("text")`, numeric values as
/// `Decimal` prints them and numbers out of range as `!digits`.
pub(crate) fn show(token: &Token<'_>) -> String {
    let text = token.text();
    match token.kind() {
        TokenKind::Word { address, value } => match value {
            Value::Number(number) => format!("Word({address},{number},{text:?})"),
            Value::Expression(expr) => format!("Word({address},{expr:?},{text:?})"),
            Value::OutOfRange(digits) => format!("Word({address},!{digits},{text:?})"),
            other => format!("Word({address},{other:?},{text:?})"),
        },
        TokenKind::Space => format!("Space({text:?})"),
        TokenKind::Comment => format!("Comment({text:?})"),
        TokenKind::Skip => format!("Skip({text:?})"),
        TokenKind::Delimiter => format!("Delimiter({text:?})"),
        TokenKind::Macro => format!("Macro({text:?})"),
        TokenKind::Other => format!("Other({text:?})"),
        other => format!("{other:?}({text:?})"),
    }
}
