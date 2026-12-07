//! Splitting a program into lines.
//!
//! NC programs come with `\r\n`, `\n` or `\r` line endings, sometimes mixed, and
//! often without a final one. [`lines`] keeps each line's terminator, so the
//! lines always join back to the exact input.

use alloc::borrow::Cow;
use alloc::string::String;
use core::iter::FusedIterator;

/// Splits a program into lines at `\r\n`, `\n` and `\r`.
///
/// Every line keeps its terminator; the last line's terminator is empty when the
/// text does not end with one. The empty program is one empty line, and a final
/// terminator does not start another line.
///
/// ```
/// use nclex::text::lines;
///
/// let parts: Vec<_> = lines("G0 X1\r\nM30")
///     .map(|line| (line.content(), line.terminator()))
///     .collect();
/// assert_eq!(parts, [("G0 X1", "\r\n"), ("M30", "")]);
/// ```
#[must_use]
pub fn lines(source: &str) -> Lines<'_> {
    Lines {
        source,
        position: 0,
        finished: false,
    }
}

/// One line of a program: its content and its terminator.
///
/// Created by [`lines`].
///
/// ```
/// use nclex::text::lines;
///
/// let line = lines("N10 G0 X1\r\nM30").next().unwrap();
/// assert_eq!(line.content(), "N10 G0 X1");
/// assert_eq!(line.terminator(), "\r\n");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Line<'a> {
    text: &'a str,
    content_len: usize,
    start: usize,
}

impl<'a> Line<'a> {
    /// The line without its terminator.
    ///
    /// ```
    /// use nclex::text::lines;
    ///
    /// let last = lines("G0 X1\nM30").last().unwrap();
    /// assert_eq!(last.content(), "M30");
    /// ```
    #[must_use]
    pub fn content(&self) -> &'a str {
        self.text.get(..self.content_len).unwrap_or_default()
    }

    /// The terminator: `"\r\n"`, `"\n"`, `"\r"`, or `""` for a last line without
    /// one.
    ///
    /// ```
    /// use nclex::text::lines;
    ///
    /// let terminators: Vec<_> = lines("A\r\nB\rC\nD").map(|l| l.terminator()).collect();
    /// assert_eq!(terminators, ["\r\n", "\r", "\n", ""]);
    /// ```
    #[must_use]
    pub fn terminator(&self) -> &'a str {
        self.text.get(self.content_len..).unwrap_or_default()
    }

    /// The content followed by the terminator, exactly as in the source.
    ///
    /// ```
    /// use nclex::text::lines;
    ///
    /// let source = "G0 X1\r\nM30\n";
    /// let joined: String = lines(source).map(|l| l.text()).collect();
    /// assert_eq!(joined, source);
    /// ```
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.text
    }

    /// The byte offset of the line in the source.
    ///
    /// ```
    /// use nclex::text::lines;
    ///
    /// let starts: Vec<_> = lines("G0\r\nM30").map(|l| l.start()).collect();
    /// assert_eq!(starts, [0, 4]);
    /// ```
    #[must_use]
    pub const fn start(&self) -> usize {
        self.start
    }

    /// The byte offset just past the line's terminator.
    ///
    /// ```
    /// use nclex::text::lines;
    ///
    /// let first = lines("G0\r\nM30").next().unwrap();
    /// assert_eq!(first.end(), 4);
    /// ```
    #[must_use]
    pub const fn end(&self) -> usize {
        self.start + self.text.len()
    }
}

/// An iterator over the lines of a program.
///
/// Created by [`lines`].
///
/// ```
/// use nclex::text::lines;
///
/// assert_eq!(lines("").count(), 1);
/// assert_eq!(lines("G0\n").count(), 1);
/// assert_eq!(lines("G0\n\n").count(), 2);
/// ```
#[derive(Debug, Clone)]
pub struct Lines<'a> {
    source: &'a str,
    position: usize,
    finished: bool,
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Line<'a>> {
        if self.finished {
            return None;
        }
        let start = self.position;
        let rest = self.source.as_bytes().get(start..).unwrap_or_default();
        let (content_len, terminator_len) =
            match rest.iter().position(|&b| b == b'\n' || b == b'\r') {
                None => (rest.len(), 0),
                Some(at) if rest.get(at..at + 2) == Some(b"\r\n") => (at, 2),
                Some(at) => (at, 1),
            };
        let end = start + content_len + terminator_len;
        // The last line is the one that reaches the end; a final terminator does
        // not start another line, and the empty program is one empty line.
        self.finished = end == self.source.len();
        self.position = end;
        let text = self.source.get(start..end).unwrap_or_default();
        Some(Line {
            text,
            content_len,
            start,
        })
    }
}

impl FusedIterator for Lines<'_> {}

/// A text encoding of NC files.
///
/// ```
/// use nclex::text::{decode, Encoding};
///
/// assert_eq!(decode(b"G0 X1").encoding(), Encoding::Utf8);
/// assert_eq!(decode(b"(\xcf\xd0\xce\xc3\xd0\xc0\xcc\xcc\xc0)").encoding(), Encoding::Cp1251);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Encoding {
    /// UTF-8.
    #[default]
    Utf8,
    /// Windows-1251 (Cyrillic), common for shop-floor programs.
    Cp1251,
    /// Latin-1 (ISO 8859-1), which defines every byte.
    Latin1,
}

/// The text of a file decoded by [`decode`].
///
/// ```
/// use nclex::text::{decode, Encoding};
///
/// let decoded = decode(b"(\xd4\xd0\xc5\xc7\xc0)\nM30");
/// assert_eq!(decoded.text(), "(ФРЕЗА)\nM30");
/// assert_eq!(decoded.encoding(), Encoding::Cp1251);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded<'a> {
    text: Cow<'a, str>,
    encoding: Encoding,
    bom: bool,
}

impl<'a> Decoded<'a> {
    /// The decoded text.
    ///
    /// ```
    /// use nclex::text::decode;
    ///
    /// assert_eq!(decode(b"\xef\xbb\xbfG0 X1").text(), "G0 X1");
    /// ```
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The encoding the bytes were decoded with.
    ///
    /// ```
    /// use nclex::text::{decode, Encoding};
    ///
    /// // 0x98 is undefined in Windows-1251, so these bytes are read as Latin-1.
    /// assert_eq!(decode(b"(\x98\xe9)").encoding(), Encoding::Latin1);
    /// ```
    #[must_use]
    pub const fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// Whether a UTF-8 byte order mark was dropped.
    ///
    /// ```
    /// use nclex::text::decode;
    ///
    /// assert!(decode(b"\xef\xbb\xbfM30").had_bom());
    /// assert!(!decode(b"M30").had_bom());
    /// ```
    #[must_use]
    pub const fn had_bom(&self) -> bool {
        self.bom
    }

    /// The decoded text, borrowed from the bytes when it needed no change.
    ///
    /// ```
    /// use std::borrow::Cow;
    /// use nclex::text::decode;
    ///
    /// assert!(matches!(decode(b"G0 X1").into_text(), Cow::Borrowed("G0 X1")));
    /// assert!(matches!(decode(b"(\xc0)").into_text(), Cow::Owned(_)));
    /// ```
    #[must_use]
    pub fn into_text(self) -> Cow<'a, str> {
        self.text
    }
}

/// Decodes the bytes of a whole file as the reference does (streaming
/// specification, R-1): UTF-8 after a byte order mark, then UTF-8, then
/// Windows-1251, then Latin-1.
///
/// ```
/// use nclex::text::decode;
///
/// // The bytes of a file, as `std::fs::read` gives them.
/// let bytes = b"%\nG0 X1 (\xc4\xc5\xd2\xc0\xcb\xdc)\nM30\n%\n";
/// assert_eq!(decode(bytes).text(), "%\nG0 X1 (ДЕТАЛЬ)\nM30\n%\n");
/// ```
#[must_use]
pub fn decode(bytes: &[u8]) -> Decoded<'_> {
    if let Some(rest) = bytes.strip_prefix(BOM) {
        return Decoded {
            text: String::from_utf8_lossy(rest),
            encoding: Encoding::Utf8,
            bom: true,
        };
    }
    let (text, encoding) = match core::str::from_utf8(bytes) {
        Ok(text) => (Cow::Borrowed(text), Encoding::Utf8),
        Err(_) if !bytes.contains(&CP1251_UNDEFINED) => (
            Cow::Owned(decode_bytes(bytes, Encoding::Cp1251)),
            Encoding::Cp1251,
        ),
        Err(_) => (
            Cow::Owned(decode_bytes(bytes, Encoding::Latin1)),
            Encoding::Latin1,
        ),
    };
    Decoded {
        text,
        encoding,
        bom: false,
    }
}

/// The UTF-8 byte order mark.
pub(crate) const BOM: &[u8] = &[0xef, 0xbb, 0xbf];

/// The one byte Windows-1251 leaves undefined.
const CP1251_UNDEFINED: u8 = 0x98;

/// The characters of the Windows-1251 bytes `80` to `FF`, as Python's `cp1251`
/// codec decodes them; `98`, undefined, is given as U+0098.
const CP1251_HIGH: [char; 128] = [
    '\u{0402}', '\u{0403}', '\u{201a}', '\u{0453}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{20ac}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040a}', '\u{040c}', '\u{040b}', '\u{040f}',
    '\u{0452}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{0098}', '\u{2122}', '\u{0459}', '\u{203a}', '\u{045a}', '\u{045c}', '\u{045b}', '\u{045f}',
    '\u{00a0}', '\u{040e}', '\u{045e}', '\u{0408}', '\u{00a4}', '\u{0490}', '\u{00a6}', '\u{00a7}',
    '\u{0401}', '\u{00a9}', '\u{0404}', '\u{00ab}', '\u{00ac}', '\u{00ad}', '\u{00ae}', '\u{0407}',
    '\u{00b0}', '\u{00b1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00b5}', '\u{00b6}', '\u{00b7}',
    '\u{0451}', '\u{2116}', '\u{0454}', '\u{00bb}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
    '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
    '\u{0418}', '\u{0419}', '\u{041a}', '\u{041b}', '\u{041c}', '\u{041d}', '\u{041e}', '\u{041f}',
    '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
    '\u{0428}', '\u{0429}', '\u{042a}', '\u{042b}', '\u{042c}', '\u{042d}', '\u{042e}', '\u{042f}',
    '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
    '\u{0438}', '\u{0439}', '\u{043a}', '\u{043b}', '\u{043c}', '\u{043d}', '\u{043e}', '\u{043f}',
    '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
    '\u{0448}', '\u{0449}', '\u{044a}', '\u{044b}', '\u{044c}', '\u{044d}', '\u{044e}', '\u{044f}',
];

/// The character of one byte in a single-byte encoding; UTF-8 is not one, and
/// its bytes are read as Latin-1.
pub(crate) fn decode_byte(byte: u8, encoding: Encoding) -> char {
    match encoding {
        Encoding::Cp1251 if byte >= 0x80 => CP1251_HIGH
            .get(usize::from(byte - 0x80))
            .copied()
            .unwrap_or(char::REPLACEMENT_CHARACTER),
        _ => char::from(byte),
    }
}

/// Bytes in a single-byte encoding, decoded.
fn decode_bytes(bytes: &[u8], encoding: Encoding) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    text.extend(bytes.iter().map(|&byte| decode_byte(byte, encoding)));
    text
}
