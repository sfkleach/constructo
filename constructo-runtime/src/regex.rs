//! The value of a `Regex`: a [`Regex`] is an I-Regexp, [RFC 9485](https://www.rfc-editor.org/rfc/rfc9485.txt), that
//! has been checked and compiled.

use crate::iregexp;
use crate::limits::MAX_GROUP_DEPTH;
use ::regex::RegexBuilder;
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

/// The most memory that a compiled pattern may take, in bytes. It is the default of the `regex` crate. The engine
/// compiles a counted repetition by copying what is repeated, so a short pattern such as `(a{1000}){1000}` can ask for
/// a great deal of it.
const SIZE_LIMIT: usize = 10 << 20;

/// How deeply the crate lets the pattern that it is given nest, which has to be enough for every pattern that the
/// parser of I-Regexp accepts. A group of ours is up to four levels to the crate, which counts the group, a repetition
/// of it, an alternation in it and the sequence that holds it, and there are a few levels more inside the innermost
/// group and around the outermost one.
const NEST_LIMIT: u32 = 4 * MAX_GROUP_DEPTH + 16;

/// How much of a text a pattern has to match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Match {
    /// The whole of the text.
    Full,
    /// A part at the start of the text.
    Prefix,
    /// A part at the end of the text.
    Suffix,
    /// A part anywhere in the text.
    Substring,
}

/// Why a text cannot be a [`Regex`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    offset: Option<usize>,
    message: String,
}

impl Error {
    /// The number of characters of the pattern that come before the error, or `None` if the error is in no one place,
    /// as when the pattern is too large.
    pub fn offset(&self) -> Option<usize> {
        self.offset
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// A regular expression, which is an I-Regexp. It is checked and compiled when it is made, so matching cannot fail.
/// A clone shares what has been compiled.
///
/// Two of them are equal if they are written the same, although others may match the same texts.
#[derive(Clone)]
pub struct Regex {
    inner: Arc<Inner>,
}

struct Inner {
    pattern: String,
    /// The pattern in the syntax of the crate, with no anchors.
    translated: String,
    full: ::regex::Regex,
    prefix: OnceLock<::regex::Regex>,
    suffix: OnceLock<::regex::Regex>,
    substring: OnceLock<::regex::Regex>,
}

/// The regexes that are in use, by their patterns, so that each distinct one is compiled once and held once, however
/// often it is written. It holds none of them alive.
struct InUse {
    by_pattern: BTreeMap<String, Weak<Inner>>,
    /// The number of entries at which those of regexes that are no longer in use are next removed.
    prune_at: usize,
}

impl InUse {
    fn find(&self, pattern: &str) -> Option<Arc<Inner>> {
        self.by_pattern.get(pattern).and_then(Weak::upgrade)
    }

    /// The regex to use for a pattern that has been compiled, which is another one if that was kept first.
    fn keep(&mut self, compiled: Inner) -> Arc<Inner> {
        if let Some(kept) = self.find(&compiled.pattern) {
            return kept;
        }
        // Removing them each time the number doubles costs no more than a constant for each regex.
        if self.by_pattern.len() >= self.prune_at {
            self.by_pattern.retain(|_, kept| kept.strong_count() > 0);
            self.prune_at = 2 * self.by_pattern.len() + 1;
        }
        let kept = Arc::new(compiled);
        self.by_pattern.insert(kept.pattern.clone(), Arc::downgrade(&kept));
        kept
    }
}

fn in_use() -> MutexGuard<'static, InUse> {
    static IN_USE: Mutex<InUse> = Mutex::new(InUse {
        by_pattern: BTreeMap::new(),
        prune_at: 0,
    });
    // Nothing that can panic leaves the map half changed, so a poisoned lock is still good.
    IN_USE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Compiles a translated pattern with the anchors of `how`.
fn compile(translated: &str, how: Match, size_limit: usize) -> Result<::regex::Regex, ::regex::Error> {
    // The group keeps the anchors outside every alternative of the pattern.
    let anchored = match how {
        Match::Full => format!(r"\A(?:{translated})\z"),
        Match::Prefix => format!(r"\A(?:{translated})"),
        Match::Suffix => format!(r"(?:{translated})\z"),
        Match::Substring => format!("(?:{translated})"),
    };
    RegexBuilder::new(&anchored)
        .size_limit(size_limit)
        .nest_limit(NEST_LIMIT)
        .build()
}

impl Regex {
    /// Checks and compiles `pattern`.
    pub fn new(pattern: &str) -> Result<Regex, Error> {
        if let Some(inner) = in_use().find(pattern) {
            return Ok(Regex { inner });
        }
        // The lock is not held while compiling, which can take a while.
        let compiled = Regex::compile_new(pattern)?;
        Ok(Regex {
            inner: in_use().keep(compiled),
        })
    }

    fn compile_new(pattern: &str) -> Result<Inner, Error> {
        let translated = iregexp::translate(pattern).map_err(|error| Error {
            offset: Some(error.offset),
            message: error.message,
        })?;
        let full = compile(&translated, Match::Full, SIZE_LIMIT).map_err(|error| Error {
            offset: None,
            message: match error {
                ::regex::Error::CompiledTooBig(limit) => {
                    format!("The pattern is too large: compiled, it is over {} MiB", limit >> 20)
                }
                // What was translated is in the syntax of the crate, so this is only a defensive check.
                error => error.to_string(),
            },
        })?;
        Ok(Inner {
            pattern: pattern.to_string(),
            translated,
            full,
            prefix: OnceLock::new(),
            suffix: OnceLock::new(),
            substring: OnceLock::new(),
        })
    }

    /// The pattern as it was written.
    pub fn as_str(&self) -> &str {
        &self.inner.pattern
    }

    /// Whether the pattern matches as much of `text` as `how` says.
    pub fn is_match(&self, how: Match, text: &str) -> bool {
        self.compiled(how).is_match(text)
    }

    fn compiled(&self, how: Match) -> &::regex::Regex {
        let inner = &*self.inner;
        let cell = match how {
            Match::Full => return &inner.full,
            Match::Prefix => &inner.prefix,
            Match::Suffix => &inner.suffix,
            Match::Substring => &inner.substring,
        };
        cell.get_or_init(|| {
            // A pattern that is searched for compiles to a little more than one that is anchored at its start, so the
            // limit is doubled here. A pattern that was accepted then always compiles.
            compile(&inner.translated, how, 2 * SIZE_LIMIT).expect("the pattern compiled when it was anchored")
        })
    }
}

impl FromStr for Regex {
    type Err = Error;

    fn from_str(pattern: &str) -> Result<Regex, Error> {
        Regex::new(pattern)
    }
}

/// Writes the pattern.
impl fmt::Display for Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Regex({:?})", self.as_str())
    }
}

impl PartialEq for Regex {
    fn eq(&self, other: &Regex) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Regex {}

impl Hash for Regex {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Match; 4] = [Match::Full, Match::Prefix, Match::Suffix, Match::Substring];

    fn regex(pattern: &str) -> Regex {
        Regex::new(pattern).unwrap_or_else(|error| panic!("{pattern:?}: {error}"))
    }

    /// Which of the four ways of matching find `pattern` in `text`, in the order of `ALL`.
    fn matches(pattern: &str, text: &str) -> [bool; 4] {
        let regex = regex(pattern);
        ALL.map(|how| regex.is_match(how, text))
    }

    #[test]
    fn each_way_of_matching_anchors_every_alternative() {
        assert_eq!(matches("a|b", "a"), [true, true, true, true]);
        assert_eq!(matches("a|b", "bx"), [false, true, false, true]);
        assert_eq!(matches("a|b", "xa"), [false, false, true, true]);
        assert_eq!(matches("a|b", "xbx"), [false, false, false, true]);
        assert_eq!(matches("a|b", "x"), [false, false, false, false]);
        assert_eq!(matches("", "x"), [false, true, true, true]);
    }

    #[test]
    fn the_anchors_of_the_crate_are_ordinary_characters() {
        assert!(regex("^a$b").is_match(Match::Full, "^a$b"));
        assert!(!regex("^a").is_match(Match::Full, "a"));
    }

    #[test]
    fn what_is_special_in_a_class_of_the_crate_is_ordinary() {
        let both = regex("[a&&b]");
        assert!(["a", "&", "b"].iter().all(|text| both.is_match(Match::Full, text)));
        let tildes = regex("[a~~a]");
        assert!(tildes.is_match(Match::Full, "a") && tildes.is_match(Match::Full, "~"));
        assert!(regex("[^^]").is_match(Match::Full, "a"));
        assert!(!regex("[^^]").is_match(Match::Full, "^"));
        assert!(regex("[--]").is_match(Match::Full, "-"));
    }

    #[test]
    fn a_dot_is_any_character_but_the_ends_of_a_line() {
        let dot = regex(".");
        for text in ["a", "é", "😀", "\t", "\u{2028}"] {
            assert!(dot.is_match(Match::Full, text), "{text:?}");
        }
        for text in ["\n", "\r", ""] {
            assert!(!dot.is_match(Match::Full, text), "{text:?}");
        }
    }

    #[test]
    fn the_crate_has_every_category() {
        for name in [
            "L", "Ll", "Lm", "Lo", "Lt", "Lu", "M", "Mc", "Me", "Mn", "N", "Nd", "Nl", "No", "P", "Pc", "Pd", "Pe",
            "Pf", "Pi", "Po", "Ps", "Z", "Zl", "Zp", "Zs", "S", "Sc", "Sk", "Sm", "So", "C", "Cc", "Cf", "Cn", "Co",
        ] {
            regex(&format!(r"\p{{{name}}}[^\P{{{name}}}]"));
        }
        assert!(regex(r"\p{Lu}\P{Lu}").is_match(Match::Full, "Éé"));
        // A code point that no character has been given, one for private use and a control character.
        for (category, text) in [("Cn", "\u{378}"), ("Co", "\u{e000}"), ("Cc", "\u{7}")] {
            for name in [category, "C"] {
                assert!(
                    regex(&format!(r"\p{{{name}}}")).is_match(Match::Full, text),
                    "{name} {text:?}"
                );
            }
        }
    }

    #[test]
    fn a_pattern_nested_as_deeply_as_the_parser_allows_is_compiled() {
        let depth = MAX_GROUP_DEPTH as usize;
        // The last shape has two groups for each time that it is repeated. A test runs on a thread with a 2 MiB stack.
        for (open, close, groups) in [
            ("(", ")", 1),
            ("(a|", ")*", 1),
            ("(b", "|c){1,1}", 1),
            ("(x|y(", ")+z)?", 2),
        ] {
            let pattern = open.repeat(depth / groups) + r"[^\p{L}]a*|b" + &close.repeat(depth / groups);
            let regex = regex(&pattern);
            for how in ALL {
                regex.is_match(how, "abc");
            }
        }
    }

    #[test]
    fn a_pattern_that_is_too_large_is_refused() {
        for pattern in ["((a{1000}){1000}){1000}", "a{4294967295}"] {
            let error = Regex::new(pattern).expect_err(pattern);
            assert_eq!(error.offset(), None);
            assert_eq!(
                error.to_string(),
                "The pattern is too large: compiled, it is over 10 MiB"
            );
        }
    }

    #[test]
    fn repeating_nothing_a_great_many_times_costs_nothing() {
        let empty = regex("((){100000}){100000}");
        assert!(empty.is_match(Match::Full, ""));
    }

    #[test]
    fn a_pattern_at_the_limit_can_be_matched_every_way() {
        // Finds the longest run of `a` that is accepted.
        let (mut accepted, mut refused) = (1_u32, 10_000_000);
        while refused - accepted > 1 {
            let count = accepted + (refused - accepted) / 2;
            match Regex::new(&format!("a{{{count}}}")) {
                Ok(_) => accepted = count,
                Err(_) => refused = count,
            }
        }
        let longest = regex(&format!("a{{{accepted}}}"));
        for how in ALL {
            assert!(!longest.is_match(how, "a"), "{how:?}");
        }
    }

    #[test]
    fn a_pattern_that_is_not_an_i_regexp_is_refused_where_it_is_wrong() {
        let error = Regex::new(r"ab\d").unwrap_err();
        assert_eq!(error.offset(), Some(2));
    }

    #[test]
    fn a_pattern_that_is_in_use_is_not_compiled_again() {
        // No other test uses this pattern, so nothing else keeps it in use.
        let pattern = "compiled-once{1,3}";
        let first = regex(pattern);
        assert!(Arc::ptr_eq(&first.inner, &regex(pattern).inner));
        let held = Arc::downgrade(&first.inner);
        drop(first);
        assert!(held.upgrade().is_none());
        assert!(regex(pattern).is_match(Match::Full, "compiled-once"));
    }

    #[test]
    fn regexes_are_equal_if_they_are_written_the_same() {
        assert_eq!(regex("a|b"), regex("a|b"));
        assert_ne!(regex("a|b"), regex("b|a"));
        let one = regex(r"\p{L}+");
        assert_eq!(one.clone(), one);
        assert_eq!(one.to_string(), r"\p{L}+");
        assert_eq!(format!("{one:?}"), r#"Regex("\\p{L}+")"#);
    }
}
