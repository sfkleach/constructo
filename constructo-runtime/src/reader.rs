//! Reading the values of a stream one at a time, as each arrives.
//!
//! The reader works in two steps. It first finds where the next value ends in the bytes of the stream, which is at the
//! first `;` that is outside a string and a comment. Then it parses the text of that one value, with the parser that
//! reads a whole text, starting at the line and column where the value began. So the parser need not be incremental,
//! and a value is read exactly as it is in a whole text.

use crate::ast::Value;
use crate::codec::Error;
use crate::diagnostics::Pos;
use crate::parser::{parse_stream_value, Experimental};
use std::io::{BufRead, ErrorKind};

/// The bytes of a byte order mark in UTF-8.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Reads the values of a stream one at a time, as each arrives.
///
/// `read` returns a value as soon as its `;` has been read, without waiting for anything after it, so it suits a pipe
/// or a connection that stays open. The line and column of a value, and of an error in it, are those in the whole
/// stream. A byte order mark at the start of the stream is removed.
///
/// An error in a value, such as a syntax error or text that is not UTF-8, is returned by the `read` of that value, and
/// the next `read` carries on with the value after it, since where the bad value ends is known. An error in reading the
/// stream, or a value over the limit of `set_max_value_bytes`, is fatal: every later `read` returns it again.
///
/// The reader is also an `Iterator` of the values, which stops after the first error.
///
/// A string that is not closed ends at the end of its line, as it does for the parser, so a `;` later on that line is
/// inside the string and does not end the value. The bad value then runs on to the next `;`, and the values after that
/// are read as usual.
pub struct Reader<R> {
    inner: R,
    /// The position in the stream at which the next value starts.
    next: Pos,
    /// Whether nothing has been read yet, so that a byte order mark is removed only at the start of the stream.
    at_start: bool,
    max_value_bytes: Option<usize>,
    /// The error that ended the stream, which every later `read` returns.
    fatal: Option<Error>,
    /// Whether the iterator has returned an error, after which it stops.
    done: bool,
}

/// Where the reader is in the text of a value as it looks for the `;` that ends it. The bytes are looked at one at a
/// time, so that a character that is split between two reads of the stream needs no special care. Most that matter are
/// ASCII, and in UTF-8 a byte below 0x80 is always a whole character. The exception is `⫽`, around the short form of a
/// `Regex`, which is the bytes `0xE2 0xAB 0xBD`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Normal,
    /// After a `/`, which starts a comment if another `/` follows it.
    Slash,
    Comment,
    String,
    /// After a `\` in a string, whose next byte is part of the escape.
    Escape,
    /// In a name, so that an `r` in it does not start a raw string.
    Word,
    /// After an `r` that starts a name, which starts a raw string if a `"` or a `#` follows it.
    R,
    /// In the `#`s that follow the `r` of a raw string, of which there have been this many.
    RawHashes(u32),
    /// In a raw string, which has no escapes, that is closed by a `"` and this many `#`s.
    RawBody(u32),
    /// After a `"` in a raw string, which closes it if the `#`s that it needs follow, of which this many have.
    RawClose {
        needed: u32,
        seen: u32,
    },
    /// After the byte `0xC2` in a raw string that is closed by this many `#`s. It starts a two-byte character, which is
    /// a control character if the next byte is from `0x80` to `0x9F`.
    RawLead(u32),
    /// After the first byte of what may be the `⫽` that opens a `Regex`.
    Open,
    /// After the first two bytes of it.
    OpenSecond,
    /// In a `Regex` between two `⫽`, which has no escapes.
    Slashed,
    /// After the byte `0xC2` in it, as `RawLead`.
    SlashedLead,
    /// After the first byte of what may be the `⫽` that closes it.
    Close,
    /// After the first two bytes of it.
    CloseSecond,
}

impl State {
    /// The state after `byte`, or `None` if the byte is the `;` that ends the value.
    fn next(self, byte: u8) -> Option<State> {
        Some(match (self, byte) {
            (State::RawHashes(n), b'#') => State::RawHashes(n.saturating_add(1)),
            (State::RawHashes(n), b'"') => State::RawBody(n),
            (State::R, b'"') => State::RawBody(0),
            (State::R, b'#') => State::RawHashes(1),
            // A raw string cannot span lines either, so the lexer ends it at a newline with an error. It does the same
            // at a control character, and goes on from there as it would outside a string. The control characters are
            // those of ASCII, and U+0080 to U+009F, which are the byte `0xC2` and then one from `0x80` to `0x9F`. The
            // byte after the first of the two is part of the character, so it is never a quote.
            (State::RawBody(_) | State::RawClose { .. } | State::RawLead(_), 0x00..=0x1F | 0x7F) => State::Normal,
            (State::RawBody(n) | State::RawClose { needed: n, .. }, 0xC2) => State::RawLead(n),
            (State::RawLead(_), 0x80..=0x9F) => State::Normal,
            (State::RawLead(n), _) => State::RawBody(n),
            (State::RawBody(0), b'"') => State::Normal,
            (State::RawBody(needed), b'"') => State::RawClose { needed, seen: 0 },
            (State::RawBody(n), _) => State::RawBody(n),
            (State::RawClose { needed, seen }, b'#') if seen + 1 >= needed => State::Normal,
            (State::RawClose { needed, seen }, b'#') => State::RawClose { needed, seen: seen + 1 },
            (State::RawClose { needed, .. }, b'"') => State::RawClose { needed, seen: 0 },
            (State::RawClose { needed, .. }, _) => State::RawBody(needed),
            // What is left is outside a string. It is framed as the lexer reads it. An `r` starts a raw string only
            // where a name could start, so not straight after a letter, a digit or `_`, which is what `Word` is for.
            (State::Normal | State::Slash | State::Word | State::R | State::RawHashes(_), _) => match byte {
                b';' => return None,
                b'"' => State::String,
                0xE2 => State::Open,
                b'/' if self == State::Slash => State::Comment,
                b'/' => State::Slash,
                b if matches!(self, State::Word | State::R) && (b.is_ascii_alphanumeric() || b == b'_') => State::Word,
                b'r' => State::R,
                b if b.is_ascii_alphanumeric() || b == b'_' => State::Word,
                _ => State::Normal,
            },
            (State::Open, 0xAB) => State::OpenSecond,
            (State::OpenSecond, 0xBD) => State::Slashed,
            // It was some other character, whose bytes after the first are neither a quote nor a `;`.
            (State::Open | State::OpenSecond, _) => return State::Normal.next(byte),
            // As a raw string does, a `Regex` that is not closed ends at a newline or a control character.
            (State::Slashed | State::SlashedLead | State::Close | State::CloseSecond, 0x00..=0x1F | 0x7F) => {
                State::Normal
            }
            (State::Slashed, 0xC2) => State::SlashedLead,
            (State::SlashedLead, 0x80..=0x9F) => State::Normal,
            (State::SlashedLead, _) => State::Slashed,
            (State::Slashed, 0xE2) => State::Close,
            (State::Slashed, _) => State::Slashed,
            (State::Close, 0xAB) => State::CloseSecond,
            (State::CloseSecond, 0xBD) => State::Normal,
            (State::Close | State::CloseSecond, _) => return State::Slashed.next(byte),
            (State::Comment, b'\n') => State::Normal,
            (State::Comment, _) => State::Comment,
            // A string cannot span lines: the lexer ends it at a newline with an error, even after a `\`, and goes on
            // with what follows as it would after a string. Doing the same here means that a string that is not closed
            // does not swallow the values on the lines after it.
            (State::String | State::Escape, b'\n') => State::Normal,
            (State::String, b'\\') => State::Escape,
            (State::String, b'"') => State::Normal,
            (State::String | State::Escape, _) => State::String,
        })
    }
}

impl<R: BufRead> Reader<R> {
    /// A reader of the values of `inner`, from its start, with no limit on the size of a value.
    pub fn new(inner: R) -> Reader<R> {
        Reader {
            inner,
            next: Pos { line: 1, col: 1 },
            at_start: true,
            max_value_bytes: None,
            fatal: None,
            done: false,
        }
    }

    /// Sets the most bytes that one value may take in the stream, counting the white space and comments before it and
    /// its `;`, or removes the limit with `None`, which is the default. A value that is longer is a fatal error, so
    /// that a value that never ends cannot use memory without limit. There is no default because no one size suits
    /// every program and every machine.
    pub fn set_max_value_bytes(&mut self, limit: Option<usize>) {
        self.max_value_bytes = limit;
    }

    /// The most bytes that one value may take in the stream, if there is a limit.
    pub fn max_value_bytes(&self) -> Option<usize> {
        self.max_value_bytes
    }

    /// The next value, or `None` at the end of the stream.
    pub fn read(&mut self) -> Result<Option<Value>, Error> {
        if let Some(error) = &self.fatal {
            return Err(error.clone());
        }
        let bytes = match self.frame() {
            Ok(bytes) => bytes,
            Err(error) => {
                self.fatal = Some(error.clone());
                return Err(error);
            }
        };
        let start = self.next;
        let mut bytes = &bytes[..];
        if std::mem::take(&mut self.at_start) {
            bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);
        }
        self.next = advance(start, bytes);
        let text = std::str::from_utf8(bytes)
            .map_err(|e| Error::at(advance(start, &bytes[..e.valid_up_to()]), "Invalid UTF-8 in the text"))?;
        parse_stream_value(text, start, Experimental::default()).map_err(|e| Error::at(e.pos, e.message))
    }

    /// The stream, where the reader has got to in it: just after the `;` of the last value read. What has not been read
    /// is still in it, including what it holds in its buffer.
    pub fn into_inner(self) -> R {
        self.inner
    }

    /// The bytes of the next value and of the white space and comments before it, with the `;` that ends it, or all
    /// that is left of the stream if no `;` ends it. They are consumed from the stream, and nothing after them is.
    fn frame(&mut self) -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::new();
        let mut state = State::Normal;
        loop {
            let available = match self.inner.fill_buf() {
                Ok(available) => available,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => {
                    // The position is counted as it is for a value that is read, without a byte order mark at the
                    // start of the stream.
                    let read = if self.at_start {
                        bytes.strip_prefix(BOM).unwrap_or(&bytes)
                    } else {
                        &bytes
                    };
                    return Err(Error::at(advance(self.next, read), e.to_string()));
                }
            };
            if available.is_empty() {
                return Ok(bytes);
            }
            let mut used = available.len();
            let mut ended = false;
            for (i, &byte) in available.iter().enumerate() {
                match state.next(byte) {
                    Some(after) => state = after,
                    None => {
                        used = i + 1;
                        ended = true;
                        break;
                    }
                }
            }
            if let Some(limit) = self.max_value_bytes {
                if bytes.len() + used > limit {
                    return Err(Error::at(
                        self.next,
                        format!("The value is longer than the limit of {} bytes", limit),
                    ));
                }
            }
            bytes.extend_from_slice(&available[..used]);
            self.inner.consume(used);
            if ended {
                return Ok(bytes);
            }
        }
    }
}

impl<R: BufRead> Iterator for Reader<R> {
    type Item = Result<Value, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let item = self.read().transpose();
        self.done = matches!(item, Some(Err(_)));
        item
    }
}

/// The position after `bytes`, which start at `pos`. A column is a character, so a byte that continues a character in
/// UTF-8 is not counted. A stream may never end, so a line or a column stops at the largest there can be rather than
/// overflow, which would panic or wrap round.
fn advance(mut pos: Pos, bytes: &[u8]) -> Pos {
    for &byte in bytes {
        if byte == b'\n' {
            pos.line = pos.line.saturating_add(1);
            pos.col = 1;
        } else if byte & 0xC0 != 0x80 {
            pos.col = pos.col.saturating_add(1);
        }
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::parse;
    use std::io::{BufReader, Read};

    /// The values that a reader gives before its first error, and the error, if any.
    fn read_all<R: BufRead>(reader: &mut Reader<R>) -> (Vec<Value>, Option<Error>) {
        let mut values = Vec::new();
        loop {
            match reader.read() {
                Ok(Some(value)) => values.push(value),
                Ok(None) => return (values, None),
                Err(error) => return (values, Some(error)),
            }
        }
    }

    /// Reads `text` one value at a time, through a buffer of `capacity` bytes.
    fn read_text(text: &str, capacity: usize) -> (Vec<Value>, Option<Error>) {
        read_all(&mut Reader::new(BufReader::with_capacity(capacity, text.as_bytes())))
    }

    const TEXTS: &[&str] = &[
        // A raw string has no escapes, so a backslash does not hide its closing quote, and a `;` in it ends nothing.
        r#"r"C:\dir\"; r"a;b"; 3"#,
        r###"r#"a "quoted"; and "# ;"#; r##"x"#; y"##; 4"###,
        "r\"not closed; 1;\n2;",
        r#"bar"x"; 1; r"y";"#,
        // The reader must frame as the lexer tokenises. An `r` starts a raw string where a name could start, so after a
        // lone `/` it does, and after a letter, a digit or `_` it does not. A control character ends the error in a
        // raw string, and what follows it is outside the string.
        r#"/r"a\";2;"#,
        r#"1r"a\";2;"#,
        r#"1.0e1r"a\";2;"#,
        r#"/ar"\";x";2;"#,
        "r\"a\t;2;",
        "r#\"\t\\\"x\";2;",
        r#"Date@"2026-12-03"; TimeOfDay@"14:30"; [OffsetDateTime@"2026-12-03T14:30Z"]"#,
        r#"TimeOfDay@"09:00"; Date@"2026-02-30"; 1"#,
        // In a `Regex` between `⫽`, a `;`, a quote or a `//` starts and ends nothing, and `⫽` in a string or a comment
        // does not start one.
        "⫽a;b//\"c⫽; [⫽;⫽, ⫽⫽]; 3",
        "\"⫽\"; 1; // ⫽\n2; r\"⫽\"; 3;",
        "x/⫽;⫽;y",
        "r⫽;⫽;",
        // Characters that share the first one or two bytes of `⫽`, outside one and inside it.
        "—; ⫼; 1; ⫽—;⫼⫽; 2;",
        // One that is not closed ends at a newline or a control character, as the lexer ends it.
        "⫽open;\n2;",
        "⫽a\t;2;",
        "⫽a\u{85};2;",
        "⫽a\u{a0};⫽;2;",
        "⫽(;⫽; 4;",
        "",
        "  // Only a comment.",
        "// Only a comment.\n",
        "1;",
        "1",
        "1;2;3",
        "1;2;3;",
        "1;;2",
        ";1",
        "1; ;",
        "a b;",
        "1; 2 3;",
        "[1, 2",
        "[1, 2;",
        "\"a;b\";",
        "\"a\\\";b\";c;",
        "x; // c;\ny;",
        "1 // No newline at the end.",
        "x;/;y",
        "x;/\"a;b\";",
        "1.;",
        "\"\\q;\";",
        "\"open;\n2;",
        "Move { x: 1, y: \"é;\" };\nnull;",
        "\"😀\"; ü; ;",
        "\u{feff}1;2;",
        "1;\u{feff}2;",
        "Some(true);\nnull;\nSome(maybe);\n",
        "Preferences {\n    show_hidden: true,\n    bookmarks: [\"/a\", \"/b\"],\n};\n",
        "{ a: [1, 2.5, -3], b: \"x\\u0041\" }; T(1, n: 2);",
        "[[[[[[[[[[1]]]]]]]]]];",
    ];

    #[test]
    fn reading_one_value_at_a_time_agrees_with_parse() {
        for text in TEXTS {
            for capacity in [1, 3, 8192] {
                let (values, error) = read_text(text, capacity);
                match parse(text) {
                    Ok(expected) => {
                        assert_eq!(error, None, "{text:?} with a buffer of {capacity}");
                        assert_eq!(values, expected, "{text:?} with a buffer of {capacity}");
                    }
                    Err(expected) => {
                        assert_eq!(error, Some(expected), "{text:?} with a buffer of {capacity}");
                    }
                }
            }
        }
    }

    /// What the first few `read`s give for `text`, the errors included, since an error in a value does not end the
    /// stream. A fatal error would repeat, so only a few are taken.
    fn read_each(text: &str, capacity: usize) -> Vec<Result<Value, Error>> {
        let mut reader = Reader::new(BufReader::with_capacity(capacity, text.as_bytes()));
        let mut each = Vec::new();
        for _ in 0..5 {
            match reader.read() {
                Ok(Some(value)) => each.push(Ok(value)),
                Ok(None) => break,
                Err(error) => each.push(Err(error)),
            }
        }
        each
    }

    #[test]
    fn a_bad_value_is_followed_by_the_values_after_it_as_the_lexer_frames_them() {
        // Each of these has a bad value, then a good `2`. The reader frames values with a state machine, and it must end
        // the bad one where the lexer ends it. That depends on where a raw string starts, which is where a name could:
        // after a lone `/` it does, and in a name it does not. It also depends on where a control character in a raw
        // string leaves it.
        let recovers = [
            r#"/r"a\";2;"#,
            r#"/ar"\";x";2;"#,
            r#"a1r"\";x";2;"#,
            "r\"a\t;2;",
            "r#\"\t\\\"x\";2;",
            "r#\"a\u{1}\"b\";2;",
            "r#\"\u{85}\\\"x\";2;",
            "r\"a\u{80}b;2;",
            "r#\"a\u{9f}\"b\";2;",
        ];
        for text in recovers {
            for capacity in [1, 3, 8192] {
                let each = read_each(text, capacity);
                assert_eq!(each.len(), 2, "{text:?} with a buffer of {capacity}: {each:?}");
                assert!(each[0].is_err(), "{text:?} with a buffer of {capacity}: {each:?}");
                // Only what it is is compared, since the position of the `2` differs from one text to the next.
                let kind = each[1].as_ref().map(|value| value.kind.clone());
                let two = Ok(crate::ast::ValueKind::Nat("2".to_string()));
                assert_eq!(kind, two, "{text:?} with a buffer of {capacity}");
            }
        }
        // After a number the `r` is not the start of a raw string, so the quote opens an ordinary string, which the
        // escaped quote and the `;` stay in, as they do for the lexer: nothing follows the error.
        for text in [r#"1r"a\";2;"#, r#"1.0e1r"a\";2;"#] {
            let each = read_each(text, 3);
            assert!(each.len() == 1 && each[0].is_err(), "{text:?}: {each:?}");
        }
    }

    #[test]
    fn a_text_of_white_space_and_comments_is_the_end() {
        assert_eq!(read_text("1;  // The end.\n  ", 1), (parse("1;").unwrap(), None));
        assert_eq!(read_text("", 1), (vec![], None));
    }

    #[test]
    fn a_semi_colon_in_a_string_or_a_comment_does_not_end_the_value() {
        let (values, error) = read_text("[\"a;\", // b;\n \"c\\\";\"];\n2;", 1);
        assert_eq!(error, None);
        assert_eq!(values.len(), 2);
        assert_eq!(values[0].as_array().unwrap().len(), 2);
    }

    /// A stream that serves its text and panics if it is read again after all of it has been consumed, as a pipe
    /// would block when the writer has written nothing more.
    struct Once {
        text: &'static [u8],
        at: usize,
    }

    impl Read for Once {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            let n = self.fill_buf()?.len().min(out.len());
            out[..n].copy_from_slice(&self.text[self.at..self.at + n]);
            self.consume(n);
            Ok(n)
        }
    }

    impl BufRead for Once {
        fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
            assert!(self.at < self.text.len(), "the reader waited for more input");
            Ok(&self.text[self.at..])
        }

        fn consume(&mut self, n: usize) {
            self.at += n;
        }
    }

    #[test]
    fn a_value_is_returned_without_reading_past_its_semi_colon() {
        let mut reader = Reader::new(Once {
            text: b"Some(true);",
            at: 0,
        });
        let value = reader.read().unwrap().unwrap();
        assert_eq!(value.tag(), Some("Some"));
    }

    #[test]
    fn positions_are_those_in_the_whole_stream() {
        let (values, error) = read_text("Some(true);\nnull;\n  Some(\"é\", [maybe;\n", 1);
        assert_eq!(values.len(), 2);
        assert_eq!(values[1].pos, Pos { line: 2, col: 1 });
        let error = error.unwrap();
        assert_eq!(error.pos(), Some(Pos { line: 3, col: 19 }));
        assert_eq!(error.message(), "Expected comma or ']'");
    }

    #[test]
    fn reading_carries_on_after_a_bad_value_but_the_iterator_stops() {
        // The `;` after the string that is not closed is inside it, so the bad value runs on to the end of `2;`.
        let text = "1;\n\"open;\n2;\n[;\n\"\\q\";\n6;";
        let mut reader = Reader::new(text.as_bytes());
        assert!(reader.read().unwrap().is_some());
        assert_eq!(reader.read().unwrap_err().message(), "Unterminated string");
        assert_eq!(reader.read().unwrap_err().message(), "Expected value");
        assert_eq!(reader.read().unwrap_err().message(), "Invalid escape in string");
        let last = reader.read().unwrap().unwrap();
        assert_eq!(last.pos, Pos { line: 6, col: 1 });
        assert!(reader.read().unwrap().is_none());

        let items: Vec<_> = Reader::new(text.as_bytes()).collect();
        assert_eq!(items.len(), 2);
        assert!(items[0].is_ok() && items[1].is_err());
    }

    #[test]
    fn text_that_is_not_utf8_is_an_error_in_its_value_only() {
        let mut reader = Reader::new(&b"1;\n2\xff;\n3;"[..]);
        assert!(reader.read().unwrap().is_some());
        let error = reader.read().unwrap_err();
        assert_eq!(error.pos(), Some(Pos { line: 2, col: 2 }));
        assert_eq!(error.message(), "Invalid UTF-8 in the text");
        assert_eq!(reader.read().unwrap().unwrap().pos, Pos { line: 3, col: 1 });
    }

    #[test]
    fn a_byte_order_mark_is_removed_only_at_the_start() {
        let (values, error) = read_text("\u{feff}1;", 1);
        assert_eq!((values[0].pos, error), (Pos { line: 1, col: 1 }, None));
        let (values, error) = read_text("1;\u{feff}2;", 1);
        assert_eq!(values.len(), 1);
        assert_eq!(error.unwrap().message(), "Unexpected character '\u{feff}'");
    }

    #[test]
    fn the_stream_is_left_just_after_the_last_value() {
        let mut reader = Reader::new(BufReader::with_capacity(4, "1;\n2; the rest".as_bytes()));
        reader.read().unwrap();
        reader.read().unwrap();
        let mut rest = String::new();
        reader.into_inner().read_to_string(&mut rest).unwrap();
        assert_eq!(rest, " the rest");
    }

    #[test]
    fn a_value_over_the_limit_is_a_fatal_error() {
        let mut reader = Reader::new("12;\n1234;\n5;".as_bytes());
        reader.set_max_value_bytes(Some(4));
        assert_eq!(reader.max_value_bytes(), Some(4));
        assert!(reader.read().unwrap().is_some());
        let error = reader.read().unwrap_err();
        assert_eq!(error.message(), "The value is longer than the limit of 4 bytes");
        assert_eq!(error.pos(), Some(Pos { line: 1, col: 4 }));
        assert_eq!(reader.read().unwrap_err(), error);
    }

    #[test]
    fn a_value_of_exactly_the_limit_is_read() {
        let mut reader = Reader::new("123;".as_bytes());
        reader.set_max_value_bytes(Some(4));
        assert!(reader.read().unwrap().is_some());
    }

    #[test]
    fn the_limit_stops_a_value_that_never_ends() {
        let mut reader = Reader::new(BufReader::new(std::io::repeat(b'[')));
        reader.set_max_value_bytes(Some(100_000));
        assert!(reader.read().is_err());
    }

    #[test]
    fn without_a_limit_a_long_value_is_read() {
        let text = format!("\"{}\";", "x".repeat(1_000_000));
        let mut reader = Reader::new(text.as_bytes());
        assert_eq!(reader.max_value_bytes(), None);
        assert_eq!(reader.read().unwrap().unwrap().as_str().unwrap().len(), 1_000_000);
    }

    /// A stream that fails whenever it is read.
    struct Broken;

    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("the disk is on fire"))
        }
    }

    /// A stream that serves its text, and then fails.
    struct FailsAfter(&'static [u8]);

    impl Read for FailsAfter {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Err(std::io::Error::other("the disk is on fire"));
            }
            let n = self.0.len().min(out.len());
            out[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    #[test]
    fn the_position_of_an_error_in_reading_does_not_count_a_byte_order_mark() {
        let mut reader = Reader::new(BufReader::new(FailsAfter(b"\xEF\xBB\xBF1")));
        assert_eq!(reader.read().unwrap_err().pos(), Some(Pos { line: 1, col: 2 }));
        let mut reader = Reader::new(BufReader::new(FailsAfter(b"1;\xEF\xBB\xBF2")));
        reader.read().unwrap();
        assert_eq!(reader.read().unwrap_err().pos(), Some(Pos { line: 1, col: 5 }));
    }

    #[test]
    fn a_position_stops_at_the_largest_rather_than_overflow() {
        let near = Pos {
            line: u32::MAX - 1,
            col: u32::MAX - 1,
        };
        assert_eq!(
            advance(near, b"abc"),
            Pos {
                line: u32::MAX - 1,
                col: u32::MAX
            }
        );
        assert_eq!(advance(near, b"\n\n\n"), Pos { line: u32::MAX, col: 1 });
        let value = parse_stream_value("  [1, 2];", near, Experimental::default())
            .unwrap()
            .unwrap();
        assert_eq!(
            value.pos,
            Pos {
                line: u32::MAX - 1,
                col: u32::MAX
            }
        );
    }

    #[test]
    fn an_error_in_reading_the_stream_is_fatal() {
        let mut reader = Reader::new(BufReader::new(Broken));
        let error = reader.read().unwrap_err();
        assert_eq!(error.message(), "the disk is on fire");
        assert_eq!(reader.read().unwrap_err(), error);
    }
}
