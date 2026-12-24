//! A [`Literal`] is a value of one of the basic types, whose type is known: `Nat`, `Int`, `Float`, `String`, `Date`,
//! `TimeOfDay`, `DateTime`, `OffsetDateTime` or `Regex`. The types are named by the markers in [`kind`], as
//! `Literal<kind::Nat>`.
//!
//! A literal holds the whole of the value, as its text, and not only what fits a Rust type: a `Nat` of any size, and a
//! `Float` with its exact decimal digits. So a program that holds a value in a type of its own, such as an exact
//! decimal or a big integer, can be given the text, and can give one back, without anything being lost on the way.
//! The narrow Rust value is there too, as [`Literal::value`], where it fits. A date or a time is written in its
//! canonical form, since its value is the whole of it, as the codec writes the type when it is not adopted.
//!
//! A literal can only be made valid. Those that are read are checked by the reader, and those that a program makes are
//! checked by [`Literal::from_text`], by the same rules, or made from a Rust value that is always valid, as by
//! [`Literal::<kind::Nat>::new`](Literal::new). A program never has to read or write Constructo's syntax itself.

use crate::ast::{Value, ValueKind};
use crate::codec;
use crate::lexer::{lex, Tok};
use crate::regex;
use crate::temporal;
use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

/// The markers of the basic types, one for each, which say what a [`Literal`] is a literal of. Each is a type with no
/// values, used only as a type argument.
pub mod kind {
    use super::*;

    mod sealed {
        pub trait Sealed {}
    }

    /// What the reader and the writer need to know of a basic type. Only the markers of this module implement it.
    pub trait Kind: sealed::Sealed {
        /// The name of the type, as `Nat`.
        const NAME: &'static str;
        /// The narrow Rust value, which [`Literal::value`] gives where the literal fits it.
        type Value<'v>;
        #[doc(hidden)]
        fn accepts(kind: &ValueKind, widening: bool) -> bool;
        #[doc(hidden)]
        fn value(kind: &ValueKind) -> Option<Self::Value<'_>>;
        #[doc(hidden)]
        fn parse(text: &str) -> Option<ValueKind>;
        /// The default of the type, as an argument that is left out has it, or `None` if it has none.
        #[doc(hidden)]
        fn default() -> Option<ValueKind>;
        /// A literal of a narrower type, which was read where this type is expected, rewritten as a literal of this
        /// type with the same value, so that it reads back as this type.
        #[doc(hidden)]
        fn widen(kind: ValueKind) -> ValueKind {
            kind
        }
        /// The literal as it is written: as it is, for a number or a string, whose text may hold more than its narrow
        /// value, such as the scale of `1.50`, or in the canonical form for a date or a time, whose value is the whole
        /// of it, as the codec writes the type when it is not adopted.
        #[doc(hidden)]
        fn written(kind: ValueKind) -> ValueKind {
            kind
        }
    }

    macro_rules! marker {
        ($(#[$doc:meta])* $name:ident) => {
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            pub enum $name {}

            impl sealed::Sealed for $name {}
        };
    }

    marker!(
        /// `Nat`, whose narrow value is a `u64`.
        Nat
    );
    marker!(
        /// `Int`, whose narrow value is an `i64`.
        Int
    );
    marker!(
        /// `Float`, whose narrow value is an `f64`.
        Float
    );
    marker!(
        /// `String`, whose narrow value is a `&str`, the same as its text.
        String
    );
    marker!(
        /// `Date`, whose narrow value is a [`temporal::Date`].
        Date
    );
    marker!(
        /// `TimeOfDay`, whose narrow value is a [`temporal::TimeOfDay`].
        TimeOfDay
    );
    marker!(
        /// `DateTime`, whose narrow value is a [`temporal::DateTime`].
        DateTime
    );
    marker!(
        /// `OffsetDateTime`, whose narrow value is a [`temporal::OffsetDateTime`].
        OffsetDateTime
    );

    marker!(
        /// `Regex`, whose narrow value is a [`regex::Regex`].
        Regex
    );

    /// The one token of a text that is a number and nothing else, so that surrounding space or a comment is refused.
    fn number(text: &str) -> Option<Tok> {
        let mut tokens = lex(text).into_iter();
        let token = tokens.next()?.tok;
        let whole = match &token {
            Tok::Nat(spelt) | Tok::Int(spelt) | Tok::Float(spelt) => spelt == text,
            _ => false,
        };
        let ended = matches!(tokens.next().map(|t| t.tok), Some(Tok::Eof));
        (whole && ended).then_some(token)
    }

    /// The number of a text, of the type `K` or of a narrower one that widens to it, as the reader accepts it where a
    /// `K` is expected with widening. It keeps the text as it is, as one that is read does.
    fn widening_number<K: Kind>(text: &str) -> Option<ValueKind> {
        let kind = match number(text)? {
            Tok::Nat(text) => ValueKind::Nat(text),
            Tok::Int(text) => ValueKind::Int(text),
            Tok::Float(text) => ValueKind::Float(text),
            _ => return None,
        };
        K::accepts(&kind, true).then_some(kind)
    }

    impl Kind for Nat {
        const NAME: &'static str = "Nat";
        type Value<'v> = u64;

        fn accepts(kind: &ValueKind, _widening: bool) -> bool {
            matches!(kind, ValueKind::Nat(_))
        }

        fn value(kind: &ValueKind) -> Option<u64> {
            match kind {
                ValueKind::Nat(text) => text.parse().ok(),
                _ => None,
            }
        }

        fn parse(text: &str) -> Option<ValueKind> {
            widening_number::<Self>(text)
        }

        fn default() -> Option<ValueKind> {
            Some(ValueKind::Nat("0".to_string()))
        }
    }

    impl Kind for Int {
        const NAME: &'static str = "Int";
        type Value<'v> = i64;

        fn accepts(kind: &ValueKind, widening: bool) -> bool {
            matches!(kind, ValueKind::Int(_)) || (widening && matches!(kind, ValueKind::Nat(_)))
        }

        fn value(kind: &ValueKind) -> Option<i64> {
            match kind {
                // The text of an `Int` has a sign, which `parse` accepts.
                ValueKind::Int(text) | ValueKind::Nat(text) => text.parse().ok(),
                _ => None,
            }
        }

        fn parse(text: &str) -> Option<ValueKind> {
            widening_number::<Self>(text)
        }

        fn default() -> Option<ValueKind> {
            Some(ValueKind::Int("+0".to_string()))
        }

        fn widen(kind: ValueKind) -> ValueKind {
            match kind {
                ValueKind::Nat(text) => ValueKind::Int(format!("+{}", text)),
                kind => kind,
            }
        }
    }

    impl Kind for Float {
        const NAME: &'static str = "Float";
        type Value<'v> = f64;

        fn accepts(kind: &ValueKind, widening: bool) -> bool {
            matches!(kind, ValueKind::Float(_)) || (widening && matches!(kind, ValueKind::Nat(_) | ValueKind::Int(_)))
        }

        /// As `codec::read_float`: `None` for a number too large for an `f64`, and no negative zero.
        fn value(kind: &ValueKind) -> Option<f64> {
            match kind {
                ValueKind::Float(text) | ValueKind::Int(text) | ValueKind::Nat(text) => {
                    let number = text.parse::<f64>().ok().filter(|number| number.is_finite())?;
                    Some(if number == 0.0 { 0.0 } else { number })
                }
                _ => None,
            }
        }

        fn parse(text: &str) -> Option<ValueKind> {
            widening_number::<Self>(text)
        }

        fn default() -> Option<ValueKind> {
            Some(ValueKind::Float("0.0".to_string()))
        }

        fn widen(kind: ValueKind) -> ValueKind {
            match kind {
                ValueKind::Nat(text) | ValueKind::Int(text) => ValueKind::Float(format!("{}.0", text)),
                kind => kind,
            }
        }
    }

    impl Kind for String {
        const NAME: &'static str = "String";
        type Value<'v> = &'v str;

        fn accepts(kind: &ValueKind, _widening: bool) -> bool {
            matches!(kind, ValueKind::Str(_))
        }

        fn value(kind: &ValueKind) -> Option<&str> {
            match kind {
                ValueKind::Str(text) => Some(text),
                _ => None,
            }
        }

        /// Any text is a string, since the text is the string itself, with nothing to escape.
        fn parse(text: &str) -> Option<ValueKind> {
            Some(ValueKind::Str(text.to_string()))
        }

        fn default() -> Option<ValueKind> {
            Some(ValueKind::Str(std::string::String::new()))
        }
    }

    impl Kind for Regex {
        const NAME: &'static str = "Regex";
        type Value<'v> = regex::Regex;

        fn accepts(kind: &ValueKind, _widening: bool) -> bool {
            matches!(kind, ValueKind::Regex(_))
        }

        /// A clone of a regex shares what has been compiled, so it is cheap.
        fn value(kind: &ValueKind) -> Option<regex::Regex> {
            match kind {
                ValueKind::Regex(value) => Some(value.clone()),
                _ => None,
            }
        }

        fn parse(text: &str) -> Option<ValueKind> {
            ValueKind::literal(Self::NAME, text.to_string())?.ok()
        }

        /// No pattern is a better default than any other.
        fn default() -> Option<ValueKind> {
            None
        }
    }

    macro_rules! temporal_kind {
        ($name:ident, $default:expr) => {
            impl Kind for $name {
                const NAME: &'static str = stringify!($name);
                type Value<'v> = temporal::$name;

                fn accepts(kind: &ValueKind, _widening: bool) -> bool {
                    matches!(kind, ValueKind::$name { .. })
                }

                fn value(kind: &ValueKind) -> Option<temporal::$name> {
                    match kind {
                        ValueKind::$name { value, .. } => Some(*value),
                        _ => None,
                    }
                }

                fn parse(text: &str) -> Option<ValueKind> {
                    ValueKind::literal(Self::NAME, text.to_string())?.ok()
                }

                fn written(kind: ValueKind) -> ValueKind {
                    match kind {
                        ValueKind::$name { value, .. } => ValueKind::$name {
                            text: value.to_string(),
                            value,
                        },
                        kind => kind,
                    }
                }

                fn default() -> Option<ValueKind> {
                    let value: Option<temporal::$name> = $default;
                    value.map(|value| ValueKind::$name {
                        text: value.to_string(),
                        value,
                    })
                }
            }
        };
    }

    // A time of day has midnight as its default. No date is a better default than any other.
    temporal_kind!(Date, None);
    temporal_kind!(TimeOfDay, Some(temporal::TimeOfDay::MIDNIGHT));
    temporal_kind!(DateTime, None);
    temporal_kind!(OffsetDateTime, None);
}

use kind::Kind;

/// A literal of the basic type `K`, which is one of the markers of [`kind`].
///
/// One that is read borrows its text from the value that was read, so reading one copies nothing. One that a program
/// makes owns its text, and is a `Literal<'static, K>`.
pub struct Literal<'a, K: Kind> {
    kind: Cow<'a, ValueKind>,
    marker: PhantomData<K>,
}

// These are written by hand because a derive would ask that the marker be `Clone` and `Debug` as a type argument,
// although no value of it is ever held.
impl<K: Kind> Clone for Literal<'_, K> {
    fn clone(&self) -> Self {
        Literal {
            kind: self.kind.clone(),
            marker: PhantomData,
        }
    }
}

impl<K: Kind> fmt::Debug for Literal<'_, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Literal<{}>({:?})", K::NAME, self.text())
    }
}

/// The text is not a literal of the type that was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidLiteral {
    message: String,
}

impl fmt::Display for InvalidLiteral {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for InvalidLiteral {}

/// So that the function of an adoption, whose error is a `String`, can use `?` on [`Literal::from_text`].
impl From<InvalidLiteral> for String {
    fn from(error: InvalidLiteral) -> String {
        error.message
    }
}

impl<'a, K: Kind> Literal<'a, K> {
    fn of(kind: Cow<'a, ValueKind>) -> Self {
        Literal {
            kind,
            marker: PhantomData,
        }
    }

    /// The literal whose text this is, checked by the rules of the reader: `"1.50"` for a `Float`, `"+5"` for an
    /// `Int`, or `"2026-12-03"` for a `Date`. The text is that of the value, without the `Date@` and the quotes of a
    /// date, and with no escapes, so any text is a `String`. A number has no space around it.
    ///
    /// A number is accepted where the reader accepts it with widening, whatever the codec's setting, since this makes
    /// a value and does not read a document: `"5"` is an `Int`, and `"5"` or `"-5"` a `Float`. It keeps its text, as
    /// one that is read does, so that the text of any literal is accepted back, and it is written as the wider type,
    /// as `+5` for an `Int`.
    pub fn from_text(text: &str) -> Result<Literal<'static, K>, InvalidLiteral> {
        match K::parse(text) {
            Some(kind) => Ok(Literal::of(Cow::Owned(kind))),
            None => Err(InvalidLiteral {
                message: format!("{:?} is not a literal of {}", text, K::NAME),
            }),
        }
    }

    /// The text of the literal as it was written, or as it was given to `from_text`, with the escapes of a string
    /// applied. A number that was read where a wider type is expected has the text that it was written with, so the
    /// text of a `Literal<kind::Int>` may be `5`.
    pub fn text(&self) -> &str {
        match self.kind.as_ref() {
            ValueKind::Nat(text) | ValueKind::Int(text) | ValueKind::Float(text) | ValueKind::Str(text) => text,
            ValueKind::Date { text, .. }
            | ValueKind::TimeOfDay { text, .. }
            | ValueKind::DateTime { text, .. }
            | ValueKind::OffsetDateTime { text, .. } => text,
            ValueKind::Regex(value) => value.as_str(),
            // A literal is only ever made of one of the kinds above, so this is a defensive check.
            _ => unreachable!("a literal holds a literal"),
        }
    }

    /// The value in its narrow Rust type, or `None` if it does not fit: a `Nat` too large for a `u64`, an `Int` too
    /// large for an `i64`, or a `Float` too large for an `f64`. A `Float` is the nearest `f64`, which is the one loss
    /// that a mapping is allowed. The other types always fit.
    pub fn value(&self) -> Option<K::Value<'_>> {
        K::value(&self.kind)
    }

    /// The literal of the default of the type, which an argument that is left out has: `0` for a `Nat`, `+0` for an
    /// `Int`, `0.0` for a `Float`, the empty string, and midnight for a `TimeOfDay`. `None` for `Date`, `DateTime` and
    /// `OffsetDateTime`, which have no default.
    pub fn default_value() -> Option<Literal<'static, K>> {
        K::default().map(|kind| Literal::of(Cow::Owned(kind)))
    }

    /// The literal with its own copy of the text, which no longer borrows from what was read.
    pub fn into_owned(self) -> Literal<'static, K> {
        Literal::of(Cow::Owned(self.kind.into_owned()))
    }

    /// The value to write. A number read where a wider type is expected is written as a literal of the wider type, as
    /// `+5` for an `Int`, so that it reads back as that type. A number or a string is written with its text, which may
    /// hold more than its narrow value, and a date or a time in its canonical form, as `2026-12-03T14:30:00Z`, as the
    /// codec writes it when it is not adopted.
    pub fn into_value(self) -> Value {
        let kind = K::written(K::widen(self.kind.into_owned()));
        Value {
            pos: crate::diagnostics::Pos { line: 1, col: 1 },
            kind,
        }
    }

    /// The literal of a value that has been read, where a `K` is expected, which is an error at the value if it is not
    /// one. With `widening`, a `Nat` is an `Int`, and a `Nat` or an `Int` is a `Float`.
    #[doc(hidden)]
    pub fn read(value: &'a Value, widening: bool) -> Result<Self, codec::Error> {
        if K::accepts(&value.kind, widening) {
            Ok(Literal::of(Cow::Borrowed(&value.kind)))
        } else {
            Err(codec::expected(K::NAME, value))
        }
    }
}

impl Literal<'static, kind::Nat> {
    /// The `Nat` of a `u64`.
    pub fn new(number: u64) -> Self {
        Literal::of(Cow::Owned(codec::nat(number).kind))
    }
}

impl Literal<'static, kind::Int> {
    /// The `Int` of an `i64`, with a sign, as `+5`.
    pub fn new(number: i64) -> Self {
        Literal::of(Cow::Owned(codec::int(number).kind))
    }
}

impl Literal<'static, kind::Float> {
    /// The `Float` of an `f64`, as the shortest text that reads back as the same `f64`. A value that is not finite has
    /// no text, and is an error.
    pub fn new(number: f64) -> Result<Self, InvalidLiteral> {
        match codec::float(number) {
            Ok(value) => Ok(Literal::of(Cow::Owned(value.kind))),
            Err(error) => Err(InvalidLiteral {
                message: error.message().to_string(),
            }),
        }
    }
}

impl Literal<'static, kind::String> {
    /// The `String` of a `&str`.
    pub fn new(text: &str) -> Self {
        Literal::of(Cow::Owned(ValueKind::Str(text.to_string())))
    }
}

macro_rules! temporal_new {
    ($name:ident, $build:ident) => {
        impl Literal<'static, kind::$name> {
            #[doc = concat!("The `", stringify!($name), "` of a [`temporal::", stringify!($name), "`], in the canonical form.")]
            pub fn new(value: temporal::$name) -> Self {
                Literal::of(Cow::Owned(codec::$build(value).kind))
            }
        }
    };
}

temporal_new!(Date, date);
temporal_new!(TimeOfDay, time_of_day);
temporal_new!(DateTime, date_time);
temporal_new!(OffsetDateTime, offset_date_time);

impl Literal<'static, kind::Regex> {
    /// The `Regex` of a [`regex::Regex`].
    pub fn new(value: regex::Regex) -> Self {
        Literal::of(Cow::Owned(codec::regex(value).kind))
    }
}

/// A `Nat` is an `Int` with the same value, as widening reads it.
impl<'a> From<Literal<'a, kind::Nat>> for Literal<'a, kind::Int> {
    fn from(nat: Literal<'a, kind::Nat>) -> Self {
        Literal::of(Cow::Owned(kind::Int::widen(nat.kind.into_owned())))
    }
}

/// A `Nat` is a `Float` with the same value, as widening reads it.
impl<'a> From<Literal<'a, kind::Nat>> for Literal<'a, kind::Float> {
    fn from(nat: Literal<'a, kind::Nat>) -> Self {
        Literal::of(Cow::Owned(kind::Float::widen(nat.kind.into_owned())))
    }
}

/// An `Int` is a `Float` with the same value, as widening reads it.
impl<'a> From<Literal<'a, kind::Int>> for Literal<'a, kind::Float> {
    fn from(int: Literal<'a, kind::Int>) -> Self {
        Literal::of(Cow::Owned(kind::Float::widen(int.kind.into_owned())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::values_text::render;

    fn written<K: Kind>(literal: Literal<'_, K>) -> std::string::String {
        render(&literal.into_value(), true).trim_end_matches(";\n").to_string()
    }

    #[test]
    fn the_whole_of_a_number_is_kept() {
        let big = Literal::<kind::Nat>::from_text("123456789012345678901234567890").unwrap();
        assert_eq!(big.value(), None);
        assert_eq!(written(big), "123456789012345678901234567890");
        let exact = Literal::<kind::Float>::from_text("1.50").unwrap();
        assert_eq!((exact.text(), exact.value()), ("1.50", Some(1.5)));
        assert_eq!(written(exact), "1.50");
        assert_eq!(Literal::<kind::Float>::from_text("1.0e400").unwrap().value(), None);
    }

    #[test]
    fn text_is_checked_by_the_rules_of_the_reader() {
        for bad in ["", " 5", "5 ", "5;", "05x", "1.", "5 // five"] {
            assert!(Literal::<kind::Nat>::from_text(bad).is_err(), "{bad:?}");
        }
        assert!(Literal::<kind::Nat>::from_text("+5").is_err());
        assert!(Literal::<kind::Nat>::from_text("5.0").is_err());
        assert!(Literal::<kind::Int>::from_text("5.0").is_err());
        assert_eq!(Literal::<kind::Int>::from_text("-5").unwrap().value(), Some(-5));
        assert!(Literal::<kind::Date>::from_text("2026-02-30").is_err());
        let error: std::string::String = Literal::<kind::Int>::from_text("5.0").unwrap_err().into();
        assert_eq!(error, "\"5.0\" is not a literal of Int");
        // The text of a string is the string itself, which needs no escapes.
        let quoted = Literal::<kind::String>::from_text("say \"hi\"\n").unwrap();
        assert_eq!(quoted.value(), Some("say \"hi\"\n"));
        assert_eq!(written(quoted), r#""say \"hi\"\n""#);
    }

    #[test]
    fn dates_keep_their_text_give_their_value_and_are_written_canonically() {
        let date = Literal::<kind::Date>::from_text("2026-12-03").unwrap();
        assert_eq!(date.value().map(|d| d.day()), Some(3));
        let at = Literal::<kind::OffsetDateTime>::from_text("2026-12-03t14:30z").unwrap();
        assert_eq!(at.text(), "2026-12-03t14:30z");
        assert_eq!(written(at), r#"OffsetDateTime@"2026-12-03T14:30:00Z""#);
        assert_eq!(
            written(Literal::<kind::TimeOfDay>::from_text("07:00").unwrap()),
            r#"TimeOfDay@"07:00:00""#
        );
        let made = Literal::<kind::TimeOfDay>::new("14:30".parse().unwrap());
        assert_eq!(written(made), r#"TimeOfDay@"14:30:00""#);
    }

    #[test]
    fn widening_keeps_the_value_and_writes_the_wider_type() {
        let nat = Literal::<kind::Nat>::new(5);
        let int: Literal<'_, kind::Int> = nat.clone().into();
        assert_eq!((int.text(), int.value()), ("+5", Some(5)));
        let float: Literal<'_, kind::Float> = nat.into();
        assert_eq!(written(float), "5.0");
        let negative: Literal<'_, kind::Float> = Literal::<kind::Int>::new(-5).into();
        assert_eq!(written(negative), "-5.0");
    }

    #[test]
    fn text_is_widened_as_the_reader_widens_it_and_keeps_its_text() {
        let int = Literal::<kind::Int>::from_text("5").unwrap();
        assert_eq!((int.text(), int.value()), ("5", Some(5)));
        assert_eq!(written(int), "+5");
        let float = Literal::<kind::Float>::from_text("-5").unwrap();
        assert_eq!((float.text(), float.value()), ("-5", Some(-5.0)));
        assert_eq!(written(float), "-5.0");
        assert_eq!(written(Literal::<kind::Float>::from_text("5").unwrap()), "5.0");
    }

    #[test]
    fn the_text_of_a_literal_that_was_read_is_accepted_back() {
        let values = codec::parse("5; -5;").unwrap();
        let int = Literal::<kind::Int>::read(&values[0], true).unwrap();
        let again = Literal::<kind::Int>::from_text(int.text()).unwrap();
        assert_eq!((again.text(), again.value()), ("5", Some(5)));
        let float = Literal::<kind::Float>::read(&values[1], true).unwrap();
        let again = Literal::<kind::Float>::from_text(float.text()).unwrap();
        assert_eq!(written(again), "-5.0");
    }

    #[test]
    fn the_default_literals_are_those_of_an_omitted_argument() {
        assert_eq!(written(Literal::<kind::Nat>::default_value().unwrap()), "0");
        assert_eq!(written(Literal::<kind::Int>::default_value().unwrap()), "+0");
        assert_eq!(written(Literal::<kind::Float>::default_value().unwrap()), "0.0");
        assert_eq!(written(Literal::<kind::String>::default_value().unwrap()), r#""""#);
        let midnight = Literal::<kind::TimeOfDay>::default_value().unwrap();
        assert_eq!(midnight.value(), Some(temporal::TimeOfDay::MIDNIGHT));
        assert!(Literal::<kind::Date>::default_value().is_none());
        assert!(Literal::<kind::DateTime>::default_value().is_none());
        assert!(Literal::<kind::OffsetDateTime>::default_value().is_none());
    }

    #[test]
    fn what_is_read_is_borrowed_and_checked() {
        let values = codec::parse(r#"5; "x"; Date@"2026-12-03";"#).unwrap();
        let int = Literal::<kind::Int>::read(&values[0], true).unwrap();
        assert!(matches!(int.kind, Cow::Borrowed(_)));
        assert_eq!((int.text(), int.value()), ("5", Some(5)));
        assert_eq!(written(int), "+5");
        let error = Literal::<kind::Int>::read(&values[0], false).unwrap_err();
        assert_eq!(error.message(), "Expected Int but found Nat");
        assert!(Literal::<kind::Float>::read(&values[1], true).is_err());
        let date = Literal::<kind::Date>::read(&values[2], false).unwrap();
        assert_eq!(date.into_owned().text(), "2026-12-03");
        assert_eq!(format!("{:?}", Literal::<kind::Nat>::new(7)), "Literal<Nat>(\"7\")");
    }
}
