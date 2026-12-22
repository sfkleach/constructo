//! I-Regexp, [RFC 9485](https://www.rfc-editor.org/rfc/rfc9485.txt), which is the dialect of the patterns of a
//! `Regex`. A pattern is checked against the grammar of the RFC's Figure 1, and written in the syntax of the `regex`
//! crate as it is checked. It is written from what was parsed, and never by editing the text, because characters that
//! are ordinary in I-Regexp, such as `^` and `$`, are not ordinary to the crate.
//!
//! What is written has no anchors. Whether a match is of the whole text or a part of it is for the caller to say.

use crate::limits::MAX_GROUP_DEPTH;
use std::fmt;

/// Why a text is not an I-Regexp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// The number of characters of the pattern that come before the error.
    pub offset: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// Checks that `pattern` is an I-Regexp and writes it as a pattern of the `regex` crate, with no anchors.
pub fn translate(pattern: &str) -> Result<String, Error> {
    let mut parser = Parser {
        chars: pattern.chars().collect(),
        at: 0,
        depth: 0,
        out: String::new(),
    };
    parser.regexp()?;
    // A branch ends only at the end of the pattern, a `|` or a `)`, and `regexp` takes every `|`.
    if parser.peek().is_some() {
        return parser.fail(parser.at, "There is no '(' for this ')'");
    }
    Ok(parser.out)
}

/// The general categories that `\p{...}` can name: a letter, and the second letters that may follow it.
const CATEGORIES: [(char, &str); 7] = [
    ('L', "lmotu"),
    ('M', "cen"),
    ('N', "dlo"),
    ('P', "cdefios"),
    ('Z', "lps"),
    ('S', "ckmo"),
    ('C', "cfno"),
];

struct Parser {
    chars: Vec<char>,
    at: usize,
    /// The number of groups that are open.
    depth: u32,
    out: String,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn peek_second(&self) -> Option<char> {
        self.chars.get(self.at + 1).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.at += 1;
        }
        found
    }

    fn fail<T>(&self, offset: usize, message: impl Into<String>) -> Result<T, Error> {
        Err(Error {
            offset,
            message: message.into(),
        })
    }

    /// `i-regexp = branch *( "|" branch )`.
    fn regexp(&mut self) -> Result<(), Error> {
        loop {
            while !matches!(self.peek(), None | Some('|') | Some(')')) {
                self.atom()?;
                self.quantifier()?;
            }
            if !self.eat('|') {
                return Ok(());
            }
            self.out.push('|');
        }
    }

    /// An atom, of which there is at least one character left.
    fn atom(&mut self) -> Result<(), Error> {
        let start = self.at;
        let c = self.chars[start];
        match c {
            '(' => self.group()?,
            '[' => self.class()?,
            '\\' => {
                self.escape()?;
            }
            '.' => {
                self.at += 1;
                self.out.push_str(r"[^\n\r]");
            }
            '*' | '+' | '?' | '{' => {
                return self.fail(start, format!("There is nothing for '{c}' to repeat"));
            }
            ']' | '}' => return self.fail(start, format!(r"A '{c}' must be written '\{c}'")),
            _ => {
                self.at += 1;
                // These are anchors to the crate.
                if matches!(c, '^' | '$') {
                    self.out.push('\\');
                }
                self.out.push(c);
            }
        }
        Ok(())
    }

    fn group(&mut self) -> Result<(), Error> {
        let start = self.at;
        // The parser is recursive, so without a limit a long run of `(` would overflow the stack.
        if self.depth == MAX_GROUP_DEPTH {
            return self.fail(start, format!("Groups are nested more than {MAX_GROUP_DEPTH} deep"));
        }
        self.depth += 1;
        self.at += 1;
        self.out.push_str("(?:");
        self.regexp()?;
        if !self.eat(')') {
            return self.fail(start, "This '(' is not closed");
        }
        self.out.push(')');
        self.depth -= 1;
        Ok(())
    }

    /// The quantifier of an atom, if it has one.
    fn quantifier(&mut self) -> Result<(), Error> {
        match self.peek() {
            Some(c @ ('*' | '+' | '?')) => {
                self.at += 1;
                self.out.push(c);
            }
            Some('{') => self.range_quantifier()?,
            _ => return Ok(()),
        }
        // To the crate a second quantifier would have a meaning, such as a lazy match.
        match self.peek() {
            Some('*' | '+' | '?' | '{') => self.fail(self.at, "A quantifier cannot follow a quantifier"),
            _ => Ok(()),
        }
    }

    /// `{n}`, `{n,}` or `{n,m}`.
    fn range_quantifier(&mut self) -> Result<(), Error> {
        let start = self.at;
        self.at += 1;
        let least = self.count()?;
        let mut written = format!("{{{least}");
        if self.eat(',') {
            written.push(',');
            if self.peek() != Some('}') {
                let most = self.count()?;
                if most < least {
                    return self.fail(
                        start,
                        format!("The counts of {{{least},{most}}} are in the wrong order"),
                    );
                }
                written.push_str(&most.to_string());
            }
        }
        if !self.eat('}') {
            return self.fail(self.at, "Expected '}' to end the count");
        }
        written.push('}');
        self.out.push_str(&written);
        Ok(())
    }

    /// The digits of a count. A count that does not fit a `u32` is more than the crate can repeat.
    fn count(&mut self) -> Result<u32, Error> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        if self.at == start {
            return self.fail(start, "Expected a number in the count");
        }
        let digits: String = self.chars[start..self.at].iter().collect();
        digits.parse().or_else(|_| self.fail(start, "The count is too large"))
    }

    /// An escape, whose `\` is next. Returns the character that it stands for, or `None` if it stands for a category.
    fn escape(&mut self) -> Result<Option<char>, Error> {
        let start = self.at;
        self.at += 1;
        let Some(c) = self.peek() else {
            return self.fail(start, r"A '\' cannot end a pattern");
        };
        self.at += 1;
        let meant = match c {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            '(' | ')' | '*' | '+' | '-' | '.' | '?' | '[' | '\\' | ']' | '^' | '{' | '|' | '}' => c,
            'p' | 'P' => {
                self.category(start, c)?;
                return Ok(None);
            }
            'd' => return self.fail(start, r"'\d' is not in I-Regexp; write '[0-9]' or '\p{Nd}'"),
            '$' => return self.fail(start, r"'\$' is not in I-Regexp, where '$' is an ordinary character"),
            _ => return self.fail(start, format!(r"'\{c}' is not an escape of I-Regexp")),
        };
        self.out.push('\\');
        self.out.push(c);
        Ok(Some(meant))
    }

    /// The `{...}` of `\p` or `\P`, whose `\` is at `start`.
    fn category(&mut self, start: usize, p: char) -> Result<(), Error> {
        if !self.eat('{') {
            return self.fail(start, format!(r"Expected '{{' after '\{p}'"));
        }
        let from = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.at += 1;
        }
        let name: String = self.chars[from..self.at].iter().collect();
        let mut letters = name.chars();
        let known = match (letters.next(), letters.next(), letters.next()) {
            (Some(first), second, None) => CATEGORIES
                .iter()
                .any(|&(letter, rest)| letter == first && second.is_none_or(|s| rest.contains(s))),
            _ => false,
        };
        if !self.eat('}') {
            return self.fail(start, format!(r"Expected '}}' to end '\{p}{{'"));
        }
        if !known {
            return self.fail(start, format!("'{name}' is not a Unicode general category of I-Regexp"));
        }
        self.out.push_str(&format!(r"\{p}{{{name}}}"));
        Ok(())
    }

    /// `[...]`. A `-` stands for itself only as the first or the last thing in it.
    fn class(&mut self) -> Result<(), Error> {
        let start = self.at;
        self.at += 1;
        self.out.push('[');
        if self.eat('^') {
            self.out.push('^');
        }
        // The grammar would read `[^]` as a class of `^`, which the RFC forbids, and so it is empty here.
        if self.peek() == Some(']') {
            return self.fail(start, "A class cannot be empty");
        }
        if self.eat('-') {
            self.out.push_str(r"\-");
        }
        loop {
            match self.peek() {
                None => return self.fail(start, "This '[' is not closed"),
                Some(']') => break,
                Some('-') if self.peek_second() == Some(']') => {
                    self.at += 1;
                    self.out.push_str(r"\-");
                }
                Some('-') if self.peek_second().is_none() => return self.fail(start, "This '[' is not closed"),
                Some('-') => {
                    return self.fail(
                        self.at,
                        r"A '-' that is not first or last in a class must be written '\-'",
                    );
                }
                Some(_) => self.class_item()?,
            }
        }
        self.at += 1;
        self.out.push(']');
        Ok(())
    }

    /// A character, a range of characters or a category, in a class.
    fn class_item(&mut self) -> Result<(), Error> {
        let start = self.at;
        let first = self.class_char()?;
        if self.peek() != Some('-') || matches!(self.peek_second(), None | Some(']')) {
            return Ok(());
        }
        let Some(first) = first else {
            return self.fail(start, "A category cannot be the end of a range");
        };
        self.at += 1;
        self.out.push('-');
        let at = self.at;
        if self.peek() == Some('-') {
            return self.fail(at, r"A '-' that ends a range must be written '\-'");
        }
        let Some(last) = self.class_char()? else {
            return self.fail(at, "A category cannot be the end of a range");
        };
        if last < first {
            return self.fail(start, "The ends of this range are in the wrong order");
        }
        Ok(())
    }

    /// A character or an escape in a class. Returns the character, or `None` for a category.
    fn class_char(&mut self) -> Result<Option<char>, Error> {
        match self.chars[self.at] {
            '\\' => self.escape(),
            c @ ('[' | ']') => self.fail(self.at, format!(r"A '{c}' in a class must be written '\{c}'")),
            c => {
                self.at += 1;
                // The crate reads `&&` and `~~` in a class as operations on sets, and a `^` at its start as negation.
                if matches!(c, '&' | '~' | '^') {
                    self.out.push('\\');
                }
                self.out.push(c);
                Ok(Some(c))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(pattern: &str) -> String {
        translate(pattern).unwrap_or_else(|error| panic!("{pattern:?}: {error}"))
    }

    fn error(pattern: &str) -> (usize, String) {
        let error = translate(pattern).expect_err(pattern);
        (error.offset, error.message)
    }

    #[test]
    fn what_means_the_same_to_the_crate_is_kept() {
        for same in [
            "",
            "abc",
            "a|b|",
            "a*b+c?",
            "a{2}b{2,}c{2,3}",
            "[a-z0-9_]",
            "[^a-z]",
            r"\(\)\*\+\-\.\?\[\\\]\^\n\r\t\{\|\}",
            r"\p{L}\P{Nd}[\p{Lu}\P{Cn}]",
            r#"é😀 #&~-,"/<=>@_`!%':;"#,
        ] {
            assert_eq!(written(same), same);
        }
    }

    #[test]
    fn what_differs_is_translated() {
        assert_eq!(written("a.b"), r"a[^\n\r]b");
        assert_eq!(written("^a$b"), r"\^a\$b");
        assert_eq!(written("(a|(b))*"), "(?:a|(?:b))*");
        assert_eq!(written("()"), "(?:)");
        assert_eq!(written("a{007}"), "a{7}");
        // A `.` and a `$` in a class are ordinary to both.
        assert_eq!(written("[.$|(){}*+?]"), "[.$|(){}*+?]");
        assert_eq!(written("[a&&b~~]"), r"[a\&\&b\~\~]");
        assert_eq!(written("[^^a^]"), r"[^\^a\^]");
    }

    #[test]
    fn a_dash_is_ordinary_first_or_last_in_a_class() {
        assert_eq!(written("[-]"), r"[\-]");
        assert_eq!(written("[^-]"), r"[^\-]");
        assert_eq!(written("[-a-]"), r"[\-a\-]");
        assert_eq!(written("[--]"), r"[\-\-]");
        assert_eq!(written("[a-z-]"), r"[a-z\-]");
        assert_eq!(written(r"[\p{L}-]"), r"[\p{L}\-]");
        assert_eq!(written(r"[\--z]"), r"[\--z]");
        assert_eq!(written("[&-~]"), r"[\&-\~]");
    }

    #[test]
    fn every_category_of_the_grammar_is_known() {
        for (letter, rest) in CATEGORIES {
            written(&format!(r"\p{{{letter}}}"));
            for second in rest.chars() {
                written(&format!(r"\p{{{letter}{second}}}"));
            }
        }
        for bad in ["", "X", "Lx", "Cs", "LC", "l", "Lul", "IsBasicLatin", "Greek"] {
            assert!(translate(&format!(r"\p{{{bad}}}")).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn what_is_not_in_the_grammar_is_refused_where_it_is() {
        for (pattern, offset) in [
            ("a)", 1),
            ("é(a", 1),
            ("*a", 0),
            ("a|+", 2),
            ("({2})", 1),
            ("a**", 2),
            ("a+?", 2),
            ("a{2}{3}", 4),
            ("a{", 2),
            ("a{,3}", 2),
            ("a{2,x}", 4),
            ("a{2", 3),
            ("a{3,1}", 1),
            ("a{4294967296}", 2),
            ("a]", 1),
            ("a}", 1),
            ("a\\", 1),
            (r"a\s", 1),
            (r"\b", 0),
            (r"\/", 0),
            (r"\u{41}", 0),
            (r"\p", 0),
            (r"\pL", 0),
            (r"\p{L", 0),
            ("[]", 0),
            ("[^]", 0),
            ("[a", 0),
            ("[a-", 0),
            ("[[a]]", 1),
            ("[[:alpha:]]", 1),
            ("[z-a]", 1),
            ("[a--]", 3),
            ("[--a]", 2),
            ("[a-b-c]", 4),
            (r"[\p{L}-z]", 1),
            (r"[a-\p{L}]", 3),
            (r"[\d]", 1),
            ("(?:a)", 1),
            ("(?i)a", 1),
        ] {
            assert_eq!(error(pattern).0, offset, "{pattern:?}: {}", error(pattern).1);
        }
    }

    #[test]
    fn a_message_says_what_to_write() {
        assert_eq!(error(r"\d").1, r"'\d' is not in I-Regexp; write '[0-9]' or '\p{Nd}'");
        assert_eq!(error("a]").1, r"A ']' must be written '\]'");
        assert_eq!(error("a{3,1}").1, "The counts of {3,1} are in the wrong order");
    }

    #[test]
    fn groups_are_nested_no_deeper_than_the_limit() {
        let nested = |depth: u32| "(".repeat(depth as usize) + &")".repeat(depth as usize);
        written(&nested(MAX_GROUP_DEPTH));
        assert_eq!(error(&nested(MAX_GROUP_DEPTH + 1)).0, MAX_GROUP_DEPTH as usize);
        // Groups that are side by side are not nested.
        written(&"()".repeat(MAX_GROUP_DEPTH as usize + 1));
        // A run that is never closed is refused without the stack growing with its length.
        assert!(translate(&"(".repeat(100_000)).is_err());
    }
}
