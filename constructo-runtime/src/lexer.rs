//! Converts the text of a types file into tokens.

use crate::ast::{LiteralError, ValueKind, FENCED_TYPES};
use crate::diagnostics::Pos;
use crate::query::read_where;

/// The words that the lexer gives their own tokens, so that they cannot be the name of anything.
pub const KEYWORDS: [&str; 2] = ["enum", "const"];

/// A token of a types file or a values file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tok {
    /// The keyword `enum`.
    Enum,
    /// The keyword `const`.
    Const,
    /// An identifier starting with an uppercase letter.
    TypeName(String),
    /// An identifier starting with a lowercase letter or underscore, other than `enum` and `const`.
    Name(String),
    /// `=`.
    Eq,
    /// `,`.
    Comma,
    /// `;`.
    Semi,
    /// `<`.
    Lt,
    /// `>`.
    Gt,
    /// `{`.
    LBrace,
    /// `}`.
    RBrace,
    /// `(`.
    LParen,
    /// `)`.
    RParen,
    /// `[`.
    LBracket,
    /// `]`.
    RBracket,
    /// `:`.
    Colon,
    /// `::`, which follows the group or the full name of a project in a qualified name.
    ColonColon,
    /// `.`, which separates the parts of the full name of a project in a qualified name.
    Dot,
    /// The postfix `?`, which is shorthand for `Option` in a type and for `Some` in a value.
    Question,
    /// `?:`, which comes between the name and the type of a field or parameter that may be left out.
    QuestionColon,
    /// An unsigned integer literal, such as `42`, with its text unchanged.
    Nat(String),
    /// A signed integer literal, such as `+8` or `-1`.
    Int(String),
    /// A floating-point literal, such as `3.0` or `-2.5e3`.
    Float(String),
    /// A string literal, with its escapes decoded.
    Str(String),
    /// A date or time literal, such as `Date@"2026-12-03"`, as the kind of value that it is.
    Fenced(ValueKind),
    /// A character that cannot start any token. The parser reports it as a syntax error.
    Invalid(char),
    /// A malformed literal. The token's position is that of the offending character.
    Error(String),
    /// A `where` after a constructor, with its expression. It is only given to a lexer that can read one.
    Where {
        /// The text of the expression.
        text: String,
        /// The position of the first character of the expression.
        at: Pos,
    },
    /// The end of the text.
    Eof,
}

/// What of the text so far decides whether a `where` is the start of a clause, kept as the tokens are made.
#[derive(Default)]
struct Declaration {
    /// The number of tokens that have been looked at.
    seen: usize,
    in_enum: bool,
    brackets: u32,
}

impl Declaration {
    /// Whether a `where` that comes after the tokens follows a constructor: it is in an `enum`, outside all brackets,
    /// and after a name or the closing bracket of a body.
    fn takes_where(&mut self, tokens: &[Token]) -> bool {
        for token in &tokens[self.seen..] {
            match token.tok {
                Tok::Enum => self.in_enum = true,
                Tok::Semi => self.in_enum = false,
                Tok::LBrace | Tok::LParen | Tok::LBracket => self.brackets = self.brackets.saturating_add(1),
                Tok::RBrace | Tok::RParen | Tok::RBracket => self.brackets = self.brackets.saturating_sub(1),
                _ => {}
            }
        }
        self.seen = tokens.len();
        let after = tokens.last().map(|token| &token.tok);
        self.in_enum
            && self.brackets == 0
            && matches!(
                after,
                Some(Tok::TypeName(_) | Tok::RBrace | Tok::RParen | Tok::RBracket)
            )
    }
}

/// A token and where it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// The token.
    pub tok: Tok,
    /// The position of its first character.
    pub pos: Pos,
}

/// Removes a byte order mark from the start of the text, as `rustc` does for a source file. Some editors add one, and it
/// is not a part of the text: the first character that is left is at line 1, col 1.
pub fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// Splits `text` into tokens, always ending with a single `Tok::Eof`. The expression of the `where` of a constructor
/// is one token, and one that cannot be read ends the tokens with its error.
pub fn lex(text: &str) -> Vec<Token> {
    lex_from(strip_bom(text), Pos { line: 1, col: 1 })
}

/// Splits `text` into tokens, as `lex` does, for a text that is a part of a longer one and starts at `start` in it, so
/// that the positions of the tokens are those in the whole. The text is not the start of the whole, so a byte order
/// mark at its start is not removed.
///
/// A position stops at the largest line or column there can be rather than overflow, which a stream that never ends
/// could otherwise make it do.
pub fn lex_from(text: &str, start: Pos) -> Vec<Token> {
    scan(text, start)
}

fn scan(text: &str, start: Pos) -> Vec<Token> {
    let mut declaration = Declaration::default();
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let (mut i, mut line, mut col) = (0usize, start.line, start.col);
    while i < chars.len() {
        let c = chars[i];
        let pos = Pos { line, col };
        if c == '\n' {
            i += 1;
            line = line.saturating_add(1);
            col = 1;
        } else if c.is_whitespace() {
            i += 1;
            col = col.saturating_add(1);
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
                col = col.saturating_add(1);
            }
        } else if c.is_ascii_digit() || c == '+' || c == '-' {
            let (tok, end, error_at) = scan_number(&chars, i);
            let (tok, pos) = match error_at {
                Some((index, message)) => (
                    Tok::Error(message),
                    Pos {
                        line,
                        col: col.saturating_add((index - i) as u32),
                    },
                ),
                None => (tok, pos),
            };
            tokens.push(Token { tok, pos });
            col = col.saturating_add((end - i) as u32);
            i = end;
        } else if c == '"' {
            let (tok, end, error_at) = match scan_string(&chars, i) {
                Ok((text, end)) => (Tok::Str(text), end, None),
                Err((index, message, resume)) => (Tok::Error(message), resume, Some(index)),
            };
            let pos = match error_at {
                Some(index) => Pos {
                    line,
                    col: col.saturating_add((index - i) as u32),
                },
                None => pos,
            };
            tokens.push(Token { tok, pos });
            col = col.saturating_add((end - i) as u32);
            i = end;
        } else if c == REGEX_QUOTE {
            let (tok, end, error_at) = scan_slashed_regex(&chars, i);
            let pos = match error_at {
                Some(index) => Pos {
                    line,
                    col: col.saturating_add((index - i) as u32),
                },
                None => pos,
            };
            tokens.push(Token { tok, pos });
            col = col.saturating_add((end - i) as u32);
            i = end;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let (start, start_col) = (i, col);
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
                col = col.saturating_add(1);
            }
            let word: String = chars[start..i].iter().collect();
            if starts_raw_string(&word, &chars, start, i) {
                let (tok, end, error_at) = match scan_raw_string(&chars, start) {
                    Ok((text, end)) => (Tok::Str(text), end, None),
                    Err((index, message, resume)) => (Tok::Error(message), resume, Some(index)),
                };
                let pos = match error_at {
                    Some(index) => Pos {
                        line,
                        col: start_col.saturating_add((index - start) as u32),
                    },
                    None => pos,
                };
                tokens.push(Token { tok, pos });
                col = start_col.saturating_add((end - start) as u32);
                i = end;
                continue;
            }
            if chars.get(i) == Some(&'@') {
                let (tok, end, error_at) = scan_fenced(&word, &chars, start, i);
                let pos = match error_at {
                    Some(index) => Pos {
                        line,
                        col: start_col.saturating_add((index - start) as u32),
                    },
                    None => pos,
                };
                tokens.push(Token { tok, pos });
                col = start_col.saturating_add((end - start) as u32);
                i = end;
                continue;
            }
            if word == "where" && declaration.takes_where(&tokens) {
                match read_where(&chars[i..], Pos { line, col }) {
                    Ok((from, to)) => {
                        // The positions are turned into places in the text by going on from here to each of them.
                        let mut go_to = |target: Pos| {
                            while i < chars.len() && (line, col) < (target.line, target.col) {
                                if chars[i] == '\n' {
                                    line = line.saturating_add(1);
                                    col = 1;
                                } else {
                                    col = col.saturating_add(1);
                                }
                                i += 1;
                            }
                            i
                        };
                        let first = go_to(from);
                        let after = go_to(to);
                        let text = chars[first..after].iter().collect();
                        tokens.push(Token {
                            tok: Tok::Where { text, at: from },
                            pos,
                        });
                        continue;
                    }
                    Err((at, message)) => {
                        tokens.push(Token {
                            tok: Tok::Error(message),
                            pos: at,
                        });
                        break;
                    }
                }
            }
            let tok = if word == KEYWORDS[0] {
                Tok::Enum
            } else if word == KEYWORDS[1] {
                Tok::Const
            } else if c.is_ascii_uppercase() {
                Tok::TypeName(word)
            } else {
                Tok::Name(word)
            };
            tokens.push(Token { tok, pos });
        } else if c == ':' && chars.get(i + 1) == Some(&':') {
            tokens.push(Token {
                tok: Tok::ColonColon,
                pos,
            });
            i += 2;
            col = col.saturating_add(2);
        } else if c == '?' && chars.get(i + 1) == Some(&':') {
            tokens.push(Token {
                tok: Tok::QuestionColon,
                pos,
            });
            i += 2;
            col = col.saturating_add(2);
        } else {
            let tok = match c {
                '=' => Tok::Eq,
                ',' => Tok::Comma,
                ';' => Tok::Semi,
                '<' => Tok::Lt,
                '>' => Tok::Gt,
                '{' => Tok::LBrace,
                '}' => Tok::RBrace,
                '(' => Tok::LParen,
                ')' => Tok::RParen,
                '[' => Tok::LBracket,
                ']' => Tok::RBracket,
                ':' => Tok::Colon,
                '.' => Tok::Dot,
                '?' => Tok::Question,
                other => Tok::Invalid(other),
            };
            tokens.push(Token { tok, pos });
            i += 1;
            col = col.saturating_add(1);
        }
    }
    tokens.push(Token {
        tok: Tok::Eof,
        pos: Pos { line, col },
    });
    tokens
}

/// Scans the rest of a literal such as `Date@"2026-12-03"`, whose name starts at `start` and is followed by the `@` at
/// `at`. No white space is allowed in it.
///
/// Returns the token, the index after the text that was consumed, and for a malformed literal the index of the error.
/// An error in the string is where it is in the string, and any other is at the name. The lexer of queries uses it too,
/// as it does `scan_string`, and it is hidden from the documentation for the same reason.
#[doc(hidden)]
pub fn scan_fenced(name: &str, chars: &[char], start: usize, at: usize) -> (Tok, usize, Option<usize>) {
    if !FENCED_TYPES.contains(&name) {
        let message = format!("Unknown literal type {}", name);
        return (Tok::Error(message), at + 1, Some(start));
    }
    let raw = chars.get(at + 1) == Some(&'r') && starts_raw_string("r", chars, at + 1, at + 2);
    if chars.get(at + 1) != Some(&'"') && !raw {
        let message = "Expected a string after '@'".to_string();
        return (Tok::Error(message), at + 1, Some(at + 1));
    }
    let scanned = if raw {
        scan_raw_string(chars, at + 1)
    } else {
        scan_string(chars, at + 1)
    };
    match scanned {
        Ok((text, end)) => {
            // The text of a raw string starts after the `@`, the `r`, the `#`s and the quote.
            let text_start = raw.then(|| at + 3 + chars[at + 2..].iter().take_while(|&&c| c == '#').count());
            let (tok, error_at) = fenced_token(name, text, start, text_start);
            (tok, end, error_at)
        }
        Err((index, message, resume)) => (Tok::Error(message), resume, Some(index)),
    }
}

/// The token of the literal of the type `name` whose string holds `text`, and if it is malformed the index of the
/// error, which is `start`, that of the literal. Where each character of the source from `text_start` is one of the
/// text, as in a raw string, what is wrong in a pattern is shown where it is. Escapes would move it.
fn fenced_token(name: &str, text: String, start: usize, text_start: Option<usize>) -> (Tok, Option<usize>) {
    match ValueKind::literal(name, text).expect("the caller gives the name of one of the types") {
        Ok(kind) => (Tok::Fenced(kind), None),
        Err(error) => {
            let in_text = match &error {
                LiteralError::Regex(error) => error.offset().zip(text_start).map(|(offset, from)| from + offset),
                LiteralError::Temporal(_) => None,
            };
            (Tok::Error(error.to_string()), Some(in_text.unwrap_or(start)))
        }
    }
}

/// The character that starts and ends the short form of a `Regex`, as in `⫽a+b⫽`.
#[doc(hidden)]
pub const REGEX_QUOTE: char = '\u{2afd}';

/// Scans the short form of a `Regex`, whose first `⫽` is at `start`. Nothing is an escape in it, as in a raw string,
/// and like a string it ends on its line and has no control characters in it.
///
/// Returns the token, the index after the text that was consumed, and for a malformed literal the index of the error.
/// The lexer of queries uses it too.
#[doc(hidden)]
pub fn scan_slashed_regex(chars: &[char], start: usize) -> (Tok, usize, Option<usize>) {
    let mut i = start + 1;
    loop {
        match chars.get(i) {
            None | Some('\n') => return (Tok::Error("Unterminated Regex".to_string()), i, Some(start)),
            Some(&REGEX_QUOTE) => break,
            Some(c) if c.is_control() => {
                return (Tok::Error("Control character in Regex".to_string()), i + 1, Some(i));
            }
            Some(_) => i += 1,
        }
    }
    let text = chars[start + 1..i].iter().collect();
    let (tok, error_at) = fenced_token("Regex", text, start, Some(start + 1));
    (tok, i + 1, error_at)
}

/// Scans a number starting at `start`, which holds a digit or a sign.
///
/// Returns the token, the index after the text that was consumed, and for a malformed number the index of the
/// character where the error was found and the message. A malformed number consumes the text up to that character.
fn scan_number(chars: &[char], start: usize) -> (Tok, usize, Option<(usize, String)>) {
    let digits_from = |mut i: usize| {
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    let signed = chars[start] == '+' || chars[start] == '-';
    let after_int = digits_from(if signed { start + 1 } else { start });
    if after_int == start + usize::from(signed) {
        let error = (start + 1, "Expected a digit after the sign".to_string());
        return (Tok::Nat(String::new()), start + 1, Some(error));
    }
    let text = |end: usize| chars[start..end].iter().collect::<String>();
    if chars.get(after_int) != Some(&'.') {
        let tok = if signed {
            Tok::Int(text(after_int))
        } else {
            Tok::Nat(text(after_int))
        };
        return (tok, after_int, None);
    }
    let after_fraction = digits_from(after_int + 1);
    if after_fraction == after_int + 1 {
        let error = (after_int + 1, "Expected a digit after the decimal point".to_string());
        return (Tok::Nat(String::new()), after_int + 1, Some(error));
    }
    let mut end = after_fraction;
    if matches!(chars.get(end), Some('e') | Some('E')) {
        let mut exponent = end + 1;
        if matches!(chars.get(exponent), Some('+') | Some('-')) {
            exponent += 1;
        }
        let after_exponent = digits_from(exponent);
        if after_exponent == exponent {
            let error = (exponent, "Expected a digit in the exponent".to_string());
            return (Tok::Nat(String::new()), exponent, Some(error));
        }
        end = after_exponent;
    }
    (Tok::Float(text(end)), end, None)
}

/// Whether the word that starts at `start` and ends at `after` is the `r` that starts a raw string: it is all of the
/// word, a `"` or a `#` follows it at once, and it does not touch a letter, a digit or `_` before it. So `bar"x"` and
/// `1r"x"` are not raw strings: a raw string starts where a name could start. The lexer of queries uses it too.
#[doc(hidden)]
pub fn starts_raw_string(word: &str, chars: &[char], start: usize, after: usize) -> bool {
    let after_name = start > 0 && (chars[start - 1].is_ascii_alphanumeric() || chars[start - 1] == '_');
    word == "r" && !after_name && matches!(chars.get(after), Some('"') | Some('#'))
}

/// Scans a raw string, whose `r` is at `start`: `r"..."`, or `r#"..."#` with any number of `#`, which lets the
/// string hold a `"` followed by fewer `#`. Nothing is an escape in it, so a backslash is kept as written. As in other
/// strings, it ends on its line and has no control characters in it.
///
/// Returns the text and the index after the closing quote and its `#`s, or, for a malformed string, what
/// `scan_string` returns. The lexer of queries uses it too.
#[doc(hidden)]
pub fn scan_raw_string(chars: &[char], start: usize) -> Result<(String, usize), (usize, String, usize)> {
    let mut i = start + 1;
    while chars.get(i) == Some(&'#') {
        i += 1;
    }
    let hashes = i - (start + 1);
    if chars.get(i) != Some(&'"') {
        return Err((i, "Expected a '\"' to open the raw string".to_string(), i));
    }
    i += 1;
    let mut text = String::new();
    loop {
        match chars.get(i) {
            None | Some('\n') => return Err((start, "Unterminated string".to_string(), i)),
            Some('"') if (1..=hashes).all(|k| chars.get(i + k) == Some(&'#')) => return Ok((text, i + 1 + hashes)),
            Some(c) if c.is_control() => return Err((i, "Control character in string".to_string(), i + 1)),
            Some(c) => {
                text.push(*c);
                i += 1;
            }
        }
    }
}

/// Scans a string literal whose opening quote is at `start`.
///
/// Returns the decoded text and the index after the closing quote. For a malformed string it returns the index of the
/// error, the message, and the index at which lexing should resume. The lexer of queries uses it too, so that a string
/// in a query is read as one in a values file is. It is hidden from the documentation, since it is there for
/// `constructo` and is not a part of the API that generated code relies on.
#[doc(hidden)]
pub fn scan_string(chars: &[char], start: usize) -> Result<(String, usize), (usize, String, usize)> {
    let mut text = String::new();
    let mut i = start + 1;
    loop {
        match chars.get(i) {
            None | Some('\n') => return Err((start, "Unterminated string".to_string(), i)),
            Some('"') => return Ok((text, i + 1)),
            Some('\\') => {
                let escape = chars.get(i + 1).copied();
                let simple = match escape {
                    Some('"') => Some('"'),
                    Some('\\') => Some('\\'),
                    Some('/') => Some('/'),
                    Some('b') => Some('\u{8}'),
                    Some('f') => Some('\u{c}'),
                    Some('n') => Some('\n'),
                    Some('r') => Some('\r'),
                    Some('t') => Some('\t'),
                    _ => None,
                };
                if let Some(c) = simple {
                    text.push(c);
                    i += 2;
                } else if escape == Some('u') {
                    match scan_unicode_escape(chars, i) {
                        Some((c, next)) => {
                            text.push(c);
                            i = next;
                        }
                        None => return Err((i, "Invalid Unicode escape".to_string(), i + 2)),
                    }
                } else {
                    return Err((i, "Invalid escape in string".to_string(), i + 2));
                }
            }
            Some(c) if c.is_control() => return Err((i, "Control character in string".to_string(), i + 1)),
            Some(c) => {
                text.push(*c);
                i += 1;
            }
        }
    }
}

/// Reads the four hex digits of a `\u` escape at `at`, pairing a high surrogate with the low surrogate that must
/// follow it. Returns the character and the index after the escape, or `None` if the escape is not valid.
fn scan_unicode_escape(chars: &[char], at: usize) -> Option<(char, usize)> {
    let unit = |at: usize| -> Option<u32> {
        let digits: String = chars.get(at + 2..at + 6)?.iter().collect();
        if digits.len() == 4 && digits.chars().all(|c| c.is_ascii_hexdigit()) {
            u32::from_str_radix(&digits, 16).ok()
        } else {
            None
        }
    };
    let first = unit(at)?;
    match first {
        0xD800..=0xDBFF => {
            // A high surrogate is only valid as the first half of a pair.
            if chars.get(at + 6) != Some(&'\\') || chars.get(at + 7) != Some(&'u') {
                return None;
            }
            let second = unit(at + 6)?;
            if !(0xDC00..=0xDFFF).contains(&second) {
                return None;
            }
            let c = char::from_u32(0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00))?;
            Some((c, at + 12))
        }
        0xDC00..=0xDFFF => None,
        _ => Some((char::from_u32(first)?, at + 6)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(text: &str) -> Vec<Tok> {
        lex(text).into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn lexes_the_parts_of_a_qualified_name() {
        assert_eq!(
            toks("acme.Shapes::Foo x: y a::b"),
            vec![
                Tok::Name("acme".into()),
                Tok::Dot,
                Tok::TypeName("Shapes".into()),
                Tok::ColonColon,
                Tok::TypeName("Foo".into()),
                Tok::Name("x".into()),
                Tok::Colon,
                Tok::Name("y".into()),
                Tok::Name("a".into()),
                Tok::ColonColon,
                Tok::Name("b".into()),
                Tok::Eof
            ]
        );
        // Three colons are `::` and then `:`, and a dot inside a number is part of the number.
        assert_eq!(toks(":::")[..2], [Tok::ColonColon, Tok::Colon]);
        assert_eq!(toks("1.5")[0], Tok::Float("1.5".into()));
    }

    #[test]
    fn lexes_the_marker_of_an_optional_part_as_one_token() {
        for text in ["a?:b", "a ?: b"] {
            assert_eq!(
                toks(text),
                vec![
                    Tok::Name("a".into()),
                    Tok::QuestionColon,
                    Tok::Name("b".into()),
                    Tok::Eof
                ]
            );
        }
        // With a space in it, it is two tokens, and the last of several `?` is the one that joins the `:`.
        assert_eq!(toks("? :")[..2], [Tok::Question, Tok::Colon]);
        assert_eq!(toks("??:")[..2], [Tok::Question, Tok::QuestionColon]);
        assert_eq!(lex("?: x")[1].pos, Pos { line: 1, col: 4 });
    }

    #[test]
    fn classifies_identifiers() {
        assert_eq!(
            toks("enum Foo bar _t"),
            vec![
                Tok::Enum,
                Tok::TypeName("Foo".into()),
                Tok::Name("bar".into()),
                Tok::Name("_t".into()),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn skips_comments_and_tracks_positions() {
        let tokens = lex("// note\n  A;");
        assert_eq!(tokens[0].pos, Pos { line: 2, col: 3 });
        assert_eq!(tokens[1].tok, Tok::Semi);
        assert_eq!(tokens[1].pos, Pos { line: 2, col: 4 });
    }

    #[test]
    fn reports_invalid_characters() {
        assert_eq!(toks("é"), vec![Tok::Invalid('é'), Tok::Eof]);
    }

    #[test]
    fn a_leading_byte_order_mark_is_not_a_token_or_a_column() {
        let with = lex("\u{feff}enum A = X;");
        assert_eq!(with, lex("enum A = X;"));
        assert_eq!(with[0].pos, Pos { line: 1, col: 1 });
        // Only one at the start is removed, and any other is not a part of a name.
        assert_eq!(lex("\u{feff}\u{feff}A")[0].tok, Tok::Invalid('\u{feff}'));
        assert_eq!(lex("A\u{feff}")[1].tok, Tok::Invalid('\u{feff}'));
    }

    #[test]
    fn lexes_numbers() {
        assert_eq!(
            toks("42 +8 -1 3.0 -2.5e3 1.5E+2"),
            vec![
                Tok::Nat("42".into()),
                Tok::Int("+8".into()),
                Tok::Int("-1".into()),
                Tok::Float("3.0".into()),
                Tok::Float("-2.5e3".into()),
                Tok::Float("1.5E+2".into()),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn reports_malformed_numbers_at_the_offending_character() {
        let error = |text: &str| {
            let t = lex(text).remove(0);
            match t.tok {
                Tok::Error(m) => (t.pos.col, m),
                other => panic!("expected an error, got {:?}", other),
            }
        };
        assert_eq!(error("3."), (3, "Expected a digit after the decimal point".to_string()));
        assert_eq!(error("+x"), (2, "Expected a digit after the sign".to_string()));
        assert_eq!(error("1.5e"), (5, "Expected a digit in the exponent".to_string()));
    }

    #[test]
    fn lexes_strings_and_decodes_escapes() {
        assert_eq!(
            toks(r#""esc \" \\ \n \u00e9 é""#)[0],
            Tok::Str("esc \" \\ \n é é".into())
        );
        assert_eq!(toks(r#""\ud83d\ude00""#)[0], Tok::Str("😀".into()));
        assert_eq!(toks(r#""""#)[0], Tok::Str(String::new()));
    }

    #[test]
    fn lexes_raw_strings_without_escapes() {
        assert_eq!(toks(r#"r"a\n\u00e9""#)[0], Tok::Str(r"a\n\u00e9".into()));
        assert_eq!(toks(r#"r"""#)[0], Tok::Str(String::new()));
        // The `#`s let the string hold a quote, and only a quote with as many `#`s ends it.
        assert_eq!(toks(r##"r#"say "hi""#"##)[0], Tok::Str(r#"say "hi""#.into()));
        assert_eq!(toks(r####"r##"a"#b"##"####)[0], Tok::Str(r##"a"#b"##.into()));
        // The text after the end is read as usual, and the `r` of another name is not the start of a raw string.
        assert_eq!(toks(r#"r"a" r"#)[1], Tok::Name("r".into()));
        assert_eq!(toks(r#"bar"a""#)[0], Tok::Name("bar".into()));
        // A raw string starts where a name could, so an `r` that touches a name or a number does not start one.
        assert_eq!(
            toks(r#"1r"a""#)[..3],
            [Tok::Nat("1".into()), Tok::Name("r".into()), Tok::Str("a".into())]
        );
        assert_eq!(toks(r#"1.5e1r"a""#)[1], Tok::Name("r".into()));
        assert_eq!(toks(r#"_r"a""#)[0], Tok::Name("_r".into()));
        assert_eq!(toks(r#"(r"a")"#)[1], Tok::Str("a".into()));
        // A literal of a basic type may be raw as well.
        assert!(matches!(toks(r#"Date@r"2026-12-03""#)[0], Tok::Fenced(_)));
    }

    #[test]
    fn reports_malformed_raw_strings() {
        let error = |text: &str| {
            let t = lex(text).remove(0);
            match t.tok {
                Tok::Error(m) => (t.pos.col, m),
                other => panic!("expected an error, got {:?}", other),
            }
        };
        assert_eq!(error("r\"oops"), (1, "Unterminated string".to_string()));
        assert_eq!(error("r#\"a\"\nb\"#"), (1, "Unterminated string".to_string()));
        assert_eq!(error("r#a"), (3, "Expected a '\"' to open the raw string".to_string()));
        assert_eq!(error("r\"a\u{1}b\""), (4, "Control character in string".to_string()));
    }

    #[test]
    fn a_bad_regex_is_shown_where_it_is_wrong_in_a_raw_string() {
        let col = |text: &str| {
            let t = lex(text).remove(0);
            assert!(
                matches!(&t.tok, Tok::Error(m) if m.starts_with("Invalid Regex: ")),
                "{:?}",
                t.tok
            );
            t.pos.col
        };
        assert_eq!(col(r#"Regex@r"ab\d""#), 11);
        assert_eq!(col(r##"Regex@r#"ab\d"#"##), 12);
        // Escapes would move the place, and a pattern that is too large is wrong in no one place.
        assert_eq!(col(r#"Regex@"ab\\d""#), 1);
        assert_eq!(col(r#"Regex@r"(a{1000}){1000}""#), 1);
    }

    #[test]
    fn a_regex_between_slashed_quotes_is_raw() {
        let pattern = |text: &str| match lex(text).remove(0).tok {
            Tok::Fenced(ValueKind::Regex(regex)) => regex.as_str().to_string(),
            other => panic!("expected a regex, got {:?}", other),
        };
        assert_eq!(pattern(r#"⫽\p{L}"//;⫽"#), r#"\p{L}"//;"#);
        assert_eq!(pattern("⫽⫽"), "");
        // The text after it is read as usual, and columns count it in characters.
        let tokens = lex("⫽é⫽;");
        assert_eq!((&tokens[1].tok, tokens[1].pos.col), (&Tok::Semi, 4));
    }

    #[test]
    fn reports_a_malformed_regex_between_slashed_quotes() {
        let error = |text: &str| {
            let t = lex(text).remove(0);
            match t.tok {
                Tok::Error(m) => (t.pos.col, m),
                other => panic!("expected an error, got {:?}", other),
            }
        };
        assert_eq!(error("⫽abc"), (1, "Unterminated Regex".to_string()));
        assert_eq!(error("⫽a\nb⫽"), (1, "Unterminated Regex".to_string()));
        assert_eq!(error("⫽a\tb⫽"), (3, "Control character in Regex".to_string()));
        assert_eq!(error(r"⫽ab\d⫽").0, 4);
        assert_eq!(error("Regex@⫽a⫽"), (7, "Expected a string after '@'".to_string()));
    }

    #[test]
    fn reports_malformed_strings() {
        let error = |text: &str| {
            let t = lex(text).remove(0);
            match t.tok {
                Tok::Error(m) => (t.pos.col, m),
                other => panic!("expected an error, got {:?}", other),
            }
        };
        assert_eq!(error("\"oops"), (1, "Unterminated string".to_string()));
        assert_eq!(error("\"oops\nmore\""), (1, "Unterminated string".to_string()));
        assert_eq!(error(r#""a\qb""#), (3, "Invalid escape in string".to_string()));
        assert_eq!(error(r#""\u12""#), (2, "Invalid Unicode escape".to_string()));
        assert_eq!(error(r#""\ud800""#), (2, "Invalid Unicode escape".to_string()));
        assert_eq!(error("\"a\u{1}b\""), (3, "Control character in string".to_string()));
    }
}
