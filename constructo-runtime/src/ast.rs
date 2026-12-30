//! The syntax trees for data-type declarations and data values.

use crate::codec;
use crate::diagnostics::Pos;
use crate::regex;
use crate::temporal;
use std::fmt;

/// The declarations of a types file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TypesFile {
    /// The enums, in the order of the file.
    pub enums: Vec<EnumDecl>,
    /// The consts, in the order of the file.
    pub consts: Vec<ConstDecl>,
}

/// `const name<Params>: Type = value;`, in which the parameters and the type may be left out together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstDecl {
    /// The name of the const.
    pub name: String,
    /// The position of the name.
    pub pos: Pos,
    /// The type parameters, which are empty if there are none.
    pub params: Vec<TypeParam>,
    /// The declared type, or `None` if it is to be inferred from the value.
    pub ty: Option<Type>,
    /// The value of the const.
    pub value: Value,
}

/// `enum Name<Params> = Variants;`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDecl {
    /// The name of the enum.
    pub name: String,
    /// The position of the name.
    pub pos: Pos,
    /// The type parameters, which are empty if there are none.
    pub params: Vec<TypeParam>,
    /// The variants, in the order of the file.
    pub variants: Vec<Variant>,
}

/// A type parameter of an enum or a const, such as the `T` of `enum List<T>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeParam {
    /// The name of the parameter.
    pub name: String,
    /// The position of the name.
    pub pos: Pos,
    /// True for a parameter written with a leading underscore, which is allowed to be unused.
    pub underscore: bool,
}

/// A variant of an enum, which is a constructor and what it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    /// The name of the constructor.
    pub name: String,
    /// The position of the name.
    pub pos: Pos,
    /// What the constructor takes.
    pub body: VariantBody,
    /// The `where` that follows the constructor, if it has one.
    pub where_clause: Option<WhereClause>,
}

/// The `where` of a constructor, which is a query expression that its values must satisfy. It is kept as it is written,
/// since queries are not read by this crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhereClause {
    /// The text of the expression.
    pub text: String,
    /// The position of the first character of the expression.
    pub pos: Pos,
    /// The names of constructors and consts in the expression, in the order in which they are written, as resolved in
    /// the project of the file. It is empty until the names of the file have been resolved.
    pub names: Vec<String>,
}

/// What the constructor of a variant takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VariantBody {
    /// A bare constructor such as `Quit`.
    Unit,
    /// A record such as `Move { x: Int, y: Int }`.
    Record(Vec<Field>),
    /// A tuple such as `Write(String)` or `Image(String, hOffset: Nat)`, possibly empty as in `Ping()`.
    Tuple(Vec<Parameter>),
    /// An array of one element type, as in `Users[User]`. It is a different form from `Users([User])`.
    Array(Type),
}

/// A parameter of a tuple constructor. Unnamed parameters come first and can only be bound by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    /// The name of the parameter, or `None` if it is unnamed.
    pub name: Option<String>,
    /// The position of the parameter.
    pub pos: Pos,
    /// Whether it is marked with `?:`, so that a use of the constructor may leave it out. Only a named one can be.
    pub optional: bool,
    /// The type of the parameter.
    pub ty: Type,
}

/// A field of a record type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// The name of the field.
    pub name: String,
    /// The position of the name.
    pub pos: Pos,
    /// Whether it is marked with `?:`, so that a use of the constructor may leave it out. No field of a record type
    /// without a constructor can be.
    pub optional: bool,
    /// The type of the field.
    pub ty: Type,
}

/// A type, as it is written in a declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    /// A named type with its arguments, such as `Nat` or `List<Int>`.
    Ref {
        /// The name of the type, as it is written.
        name: String,
        /// The position of the name.
        pos: Pos,
        /// The type arguments, which are empty if there are none.
        args: Vec<Type>,
    },
    /// An array of one element type, such as `[Nat]`.
    Array(Box<Type>),
    /// A record type without a name, such as `{ x: Int }`.
    Record(Vec<Field>),
}

/// A data value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    /// The position of the start of the value.
    pub pos: Pos,
    /// What the value is.
    pub kind: ValueKind,
}

/// The kinds of a data value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueKind {
    /// The literals keep their text, so that checking them against a type can decide how to interpret them.
    /// An unsigned integer literal, such as `42`.
    Nat(String),
    /// A signed integer literal, such as `+8` or `-1`.
    Int(String),
    /// A floating-point literal, such as `3.0` or `-2.5e3`.
    Float(String),
    /// A string literal, with its escapes decoded.
    Str(String),
    /// A date literal, such as `Date@"2026-12-03"`. The `text` of this and of the other date and time literals is the
    /// content of the string as written, which may not be canonical. So equality is of the spelling: two
    /// `OffsetDateTime`s that name one instant in different ways are unequal here, though their `value`s are equal.
    Date {
        /// The content of the string.
        text: String,
        /// What it says.
        value: temporal::Date,
    },
    /// A time literal, such as `TimeOfDay@"14:30:00"`.
    TimeOfDay {
        /// The content of the string.
        text: String,
        /// What it says.
        value: temporal::TimeOfDay,
    },
    /// A date-time literal, such as `DateTime@"2026-12-03T14:30:00"`.
    DateTime {
        /// The content of the string.
        text: String,
        /// What it says.
        value: temporal::DateTime,
    },
    /// An offset date-time literal, such as `OffsetDateTime@"2026-12-03T14:30:00Z"`.
    OffsetDateTime {
        /// The content of the string.
        text: String,
        /// What it says.
        value: temporal::OffsetDateTime,
    },
    /// A regex literal, such as `Regex@r"\p{Lu}+"`. It holds the pattern, checked and compiled.
    Regex(regex::Regex),
    /// An array, such as `[1, 2]`.
    Array(Vec<Value>),
    /// A record without a constructor, such as `{ x: 1 }`.
    Record(Vec<Member>),
    /// A constructor, optionally followed by a record, a tuple or an array, as in `Quit`, `Move { x: 1 }`,
    /// `Write("hi")` or `Users[u1, u2]`.
    /// A name that starts with a lower-case letter or `_` is a reference to a const, which takes no body, and any other
    /// name is a constructor.
    Tagged {
        /// The name, as it is written, which may be qualified.
        name: String,
        /// What follows the name, or `None` if nothing does.
        body: Option<TaggedBody>,
    },
}

/// The names of the types whose literals are written as a string after the name, as `Date@"2026-12-03"`.
pub(crate) const FENCED_TYPES: [&str; 5] = ["Date", "TimeOfDay", "DateTime", "OffsetDateTime", "Regex"];

/// Why a text is not the text of a literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiteralError {
    /// The text is not a date or a time of the type that was asked for.
    Temporal(temporal::ParseError),
    /// The text cannot be a `Regex`.
    Regex(regex::Error),
}

impl fmt::Display for LiteralError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LiteralError::Temporal(error) => error.fmt(f),
            LiteralError::Regex(error) => write!(f, "Invalid Regex: {}", error),
        }
    }
}

impl std::error::Error for LiteralError {}

impl ValueKind {
    /// The literal of the type called `type_name` whose string holds `text`, as in `Date@"2026-12-03"`. `None` if
    /// the name is not that of a date or time type or `Regex`, and an error if the text is not a value of the type.
    pub fn literal(type_name: &str, text: String) -> Option<Result<ValueKind, LiteralError>> {
        let temporal = LiteralError::Temporal;
        Some(match type_name {
            "Date" => text
                .parse()
                .map(|value| ValueKind::Date { text, value })
                .map_err(temporal),
            "TimeOfDay" => text
                .parse()
                .map(|value| ValueKind::TimeOfDay { text, value })
                .map_err(temporal),
            "DateTime" => text
                .parse()
                .map(|value| ValueKind::DateTime { text, value })
                .map_err(temporal),
            "OffsetDateTime" => text
                .parse()
                .map(|value| ValueKind::OffsetDateTime { text, value })
                .map_err(temporal),
            "Regex" => text.parse().map(ValueKind::Regex).map_err(LiteralError::Regex),
            _ => return None,
        })
    }
}

/// What follows the name of a constructor in a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaggedBody {
    /// A record, such as the `{ x: 1 }` of `Move { x: 1 }`.
    Record(Vec<Member>),
    /// A tuple, possibly empty as in `Ping()`. Positional arguments come before any named ones.
    Tuple(Vec<Argument>),
    /// An array, possibly empty as in `Users[]`. It has no names, so every element is an ordinary value.
    Array(Vec<Value>),
}

/// An argument of a tuple constructor, which is either positional or given by the name of a parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argument {
    /// The name of the parameter, or `None` if the argument is positional.
    pub name: Option<String>,
    /// The position of the argument.
    pub pos: Pos,
    /// The value of the argument.
    pub value: Value,
}

/// A member of a record value, `name: value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// The name of the member.
    pub name: String,
    /// The position of the name.
    pub pos: Pos,
    /// The value of the member.
    pub value: Value,
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Ref { name, args, .. } => {
                write!(f, "{}", name)?;
                if !args.is_empty() {
                    let args: Vec<String> = args.iter().map(|t| t.to_string()).collect();
                    write!(f, "<{}>", args.join(", "))?;
                }
                Ok(())
            }
            Type::Array(element) => write!(f, "[{}]", element),
            Type::Record(fields) if fields.is_empty() => write!(f, "{{}}"),
            Type::Record(fields) => {
                let fields: Vec<String> = fields
                    .iter()
                    .map(|field| format!("{}: {}", field.name, field.ty))
                    .collect();
                write!(f, "{{ {} }}", fields.join(", "))
            }
        }
    }
}

impl Value {
    /// The name of a tagged value, as it is written, such as `Follow` for `Follow` or `Preferences` for
    /// `Preferences { ... }`, whatever follows the name. A name that starts with a lower-case letter or `_`, such as
    /// `true`, is a reference to a const, which is not resolved. `None` for any other kind of value.
    pub fn tag(&self) -> Option<&str> {
        match &self.kind {
            ValueKind::Tagged { name, .. } => Some(name),
            _ => None,
        }
    }

    /// The members of a record, either untagged, as in `{ x: 1 }`, or after a tag, as in `Move { x: 1 }`. `None` for
    /// any other kind of value.
    pub fn members(&self) -> Option<&[Member]> {
        match &self.kind {
            ValueKind::Record(members)
            | ValueKind::Tagged {
                body: Some(TaggedBody::Record(members)),
                ..
            } => Some(members),
            _ => None,
        }
    }

    /// The value of the member called `name` of a record, as for `members`. `None` if the value is not a record or
    /// has no such member. A duplicate member is not an error here: the first is found.
    pub fn field(&self, name: &str) -> Option<&Value> {
        self.members()?.iter().find(|m| m.name == name).map(|m| &m.value)
    }

    /// The value of the member called `name` of a record, as for `field`, or an error at this value that says why
    /// there is none, in the words of `check`: `Missing field layout in Preferences`, or for a value that is not a
    /// record, `Expected a record but found Nat`. A duplicate member is not an error here: the first is found.
    ///
    /// A value does not know its types, so the error is the same for a field that its constructor declares as optional
    /// and that was left out. Use `field` for such a field, and take `None` to be the default of its type.
    pub fn require_field(&self, name: &str) -> Result<&Value, codec::Error> {
        let Some(members) = self.members() else {
            return Err(codec::expected("a record", self));
        };
        match members.iter().find(|m| m.name == name) {
            Some(member) => Ok(&member.value),
            None => {
                let owner = self.tag().unwrap_or("record");
                Err(codec::Error::at(
                    self.pos,
                    format!("Missing field {} in {}", name, owner),
                ))
            }
        }
    }

    /// The value of the member called `name` of a record, which can be changed, or the same error as
    /// `require_field`. A duplicate member is not an error here: the first is found.
    pub fn require_field_mut(&mut self, name: &str) -> Result<&mut Value, codec::Error> {
        // The checks are made by `require_field`, before anything is borrowed mutably, because its error must look at
        // `self`, which a mutable borrow being returned would not allow.
        self.require_field(name)?;
        let members = match &mut self.kind {
            ValueKind::Record(members)
            | ValueKind::Tagged {
                body: Some(TaggedBody::Record(members)),
                ..
            } => members,
            _ => unreachable!("require_field has found a record"),
        };
        match members.iter_mut().find(|m| m.name == name) {
            Some(member) => Ok(&mut member.value),
            None => unreachable!("require_field has found the member"),
        }
    }

    // The `as_` accessors convert a value that should be of one kind, and are an error at the value if it is not, in
    // the words of `check`, such as `Expected String but found Nat`.

    /// The text of a string.
    pub fn as_str(&self) -> Result<&str, codec::Error> {
        match &self.kind {
            ValueKind::Str(text) => Ok(text),
            _ => Err(codec::expected("String", self)),
        }
    }

    /// The date of a date literal.
    pub fn as_date(&self) -> Result<temporal::Date, codec::Error> {
        match &self.kind {
            ValueKind::Date { value, .. } => Ok(*value),
            _ => Err(codec::expected("Date", self)),
        }
    }

    /// The time of a time literal.
    pub fn as_time_of_day(&self) -> Result<temporal::TimeOfDay, codec::Error> {
        match &self.kind {
            ValueKind::TimeOfDay { value, .. } => Ok(*value),
            _ => Err(codec::expected("TimeOfDay", self)),
        }
    }

    /// The date-time of a date-time literal.
    pub fn as_date_time(&self) -> Result<temporal::DateTime, codec::Error> {
        match &self.kind {
            ValueKind::DateTime { value, .. } => Ok(*value),
            _ => Err(codec::expected("DateTime", self)),
        }
    }

    /// The offset date-time of an offset date-time literal.
    pub fn as_offset_date_time(&self) -> Result<temporal::OffsetDateTime, codec::Error> {
        match &self.kind {
            ValueKind::OffsetDateTime { value, .. } => Ok(*value),
            _ => Err(codec::expected("OffsetDateTime", self)),
        }
    }

    /// The regex of a regex literal.
    pub fn as_regex(&self) -> Result<regex::Regex, codec::Error> {
        match &self.kind {
            ValueKind::Regex(value) => Ok(value.clone()),
            _ => Err(codec::expected("Regex", self)),
        }
    }

    /// The elements of an array, either untagged, as in `[1, 2]`, or after a tag, as in `Users[u1, u2]`.
    pub fn as_array(&self) -> Result<&[Value], codec::Error> {
        match &self.kind {
            ValueKind::Array(items)
            | ValueKind::Tagged {
                body: Some(TaggedBody::Array(items)),
                ..
            } => Ok(items),
            _ => Err(codec::expected("an array", self)),
        }
    }

    /// The elements of an array, as for `as_array`, which can be changed, added to and taken away from.
    pub fn as_array_mut(&mut self) -> Result<&mut Vec<Value>, codec::Error> {
        // The check is made by `as_array`, before anything is borrowed mutably, because its error must look at `self`,
        // which a mutable borrow being returned would not allow.
        self.as_array()?;
        match &mut self.kind {
            ValueKind::Array(items)
            | ValueKind::Tagged {
                body: Some(TaggedBody::Array(items)),
                ..
            } => Ok(items),
            _ => unreachable!("as_array has found an array"),
        }
    }

    /// A `Bool` of the prelude: `True` or `False`, or `true` or `false`, which are the prelude's consts for them, or
    /// the full names `constructo.prelude::True` and `constructo.prelude::False`, which a codec writes with
    /// `Names::Full`. These names are known here, although the syntax knows no types, because a `Bool` is too common
    /// for every reader to work this out again. They are accepted even when the prelude is not loaded.
    pub fn as_bool(&self) -> Result<bool, codec::Error> {
        match &self.kind {
            ValueKind::Tagged { name, body: None } => match name.as_str() {
                "true" | "True" | "constructo.prelude::True" => Ok(true),
                "false" | "False" | "constructo.prelude::False" => Ok(false),
                _ => Err(codec::expected("Bool", self)),
            },
            _ => Err(codec::expected("Bool", self)),
        }
    }

    /// An `Option` of the prelude: `None` for `None`, or `null`, which is the prelude's const for it, and the value
    /// inside for `Some(x)`. The full names `constructo.prelude::None`, `constructo.prelude::null` and
    /// `constructo.prelude::Some` are accepted too. As for `as_bool`, these names are known here because an `Option` is
    /// too common for every reader to work this out again, and they are accepted even when the prelude is not loaded.
    /// The value inside is not checked, since its type is not known here, and is for the caller to read.
    ///
    /// A `Some` or a `None` with the wrong body is an error with the message of `constructo check`, such as
    /// `Constructor Some takes 1 value(s) but has 2`, and anything else is `Expected Option but found ...`.
    pub fn as_option(&self) -> Result<Option<&Value>, codec::Error> {
        let ValueKind::Tagged { name, body } = &self.kind else {
            return Err(codec::expected("Option", self));
        };
        match (name.as_str(), body) {
            ("None" | "constructo.prelude::None" | "null" | "constructo.prelude::null", None) => Ok(None),
            ("None" | "constructo.prelude::None", Some(_)) => Err(codec::Error::at(
                self.pos,
                format!("Constructor {} takes no fields", name),
            )),
            ("Some" | "constructo.prelude::Some", Some(TaggedBody::Tuple(args))) => {
                let [inside] = codec::arguments(args, [(None, false)], name, self.pos)?;
                Ok(Some(inside.expect("a parameter without a name is always bound")))
            }
            ("Some" | "constructo.prelude::Some", _) => Err(codec::Error::at(
                self.pos,
                format!("Constructor {} takes a tuple", name),
            )),
            _ => Err(codec::expected("Option", self)),
        }
    }

    /// A `Nat`, as a `u64`. A number that is too large is an error at it.
    pub fn as_u64(&self) -> Result<u64, codec::Error> {
        codec::read_nat(self)
    }

    /// An `Int`, or a `Nat` widened to one, as an `i64`. A number that is too large is an error at it.
    pub fn as_i64(&self) -> Result<i64, codec::Error> {
        codec::read_int(self, true)
    }

    /// A `Float`, or a `Nat` or an `Int` widened to one, as the nearest `f64`. A number too large for an `f64` is an
    /// error at it.
    pub fn as_f64(&self) -> Result<f64, codec::Error> {
        codec::read_float(self, true)
    }

    /// Collects the names that the value uses on their own or as the tag of a body, with their positions. Any of them
    /// may refer to a const, which is for the caller to decide.
    pub fn names<'a>(&'a self, out: &mut Vec<(&'a str, Pos)>) {
        match &self.kind {
            ValueKind::Array(items) => items.iter().for_each(|item| item.names(out)),
            ValueKind::Record(members) => members.iter().for_each(|m| m.value.names(out)),
            ValueKind::Tagged { name, body } => {
                out.push((name, self.pos));
                match body {
                    Some(TaggedBody::Record(members)) => members.iter().for_each(|m| m.value.names(out)),
                    Some(TaggedBody::Tuple(items)) => items.iter().for_each(|item| item.value.names(out)),
                    Some(TaggedBody::Array(items)) => items.iter().for_each(|item| item.names(out)),
                    None => {}
                }
            }
            ValueKind::Nat(_)
            | ValueKind::Int(_)
            | ValueKind::Float(_)
            | ValueKind::Str(_)
            | ValueKind::Date { .. }
            | ValueKind::TimeOfDay { .. }
            | ValueKind::DateTime { .. }
            | ValueKind::OffsetDateTime { .. }
            | ValueKind::Regex(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::codec::parse_one;

    #[test]
    fn each_date_and_time_literal_has_its_accessor() {
        let read = |text: &str| parse_one(text).unwrap();
        assert_eq!(
            read(r#"Date@"2026-12-03""#).as_date().unwrap().to_string(),
            "2026-12-03"
        );
        assert_eq!(
            read(r#"TimeOfDay@"14:30""#).as_time_of_day().unwrap().to_string(),
            "14:30:00"
        );
        let local = read(r#"DateTime@"2026-12-03 14:30""#).as_date_time().unwrap();
        assert_eq!(local.to_string(), "2026-12-03T14:30:00");
        let offset = read(r#"OffsetDateTime@"2026-12-03T14:30+01:00""#);
        assert_eq!(offset.as_offset_date_time().unwrap().offset_minutes(), 60);
        let error = read(r#""2026-12-03""#).as_date().unwrap_err();
        assert!(error.to_string().contains("Expected Date but found String"), "{error}");
    }

    #[test]
    fn equality_of_literals_is_of_the_spelling() {
        let one = parse_one(r#"OffsetDateTime@"2026-12-03T14:30+01:00""#).unwrap();
        let other = parse_one(r#"OffsetDateTime@"2026-12-03T13:30Z""#).unwrap();
        assert_ne!(one.kind, other.kind);
        assert_eq!(one.as_offset_date_time().unwrap(), other.as_offset_date_time().unwrap());
    }

    #[test]
    fn a_tag_is_the_name_whatever_follows_it() {
        assert_eq!(parse_one("Follow").unwrap().tag(), Some("Follow"));
        assert_eq!(parse_one("Move { x: 1 }").unwrap().tag(), Some("Move"));
        assert_eq!(parse_one("Write(\"hi\")").unwrap().tag(), Some("Write"));
        assert_eq!(parse_one("true").unwrap().tag(), Some("true"));
        assert_eq!(parse_one("\"Follow\"").unwrap().tag(), None);
        assert_eq!(parse_one("{ x: 1 }").unwrap().tag(), None);
    }

    #[test]
    fn members_are_those_of_a_record_tagged_or_not() {
        let names = |text: &str| {
            parse_one(text)
                .unwrap()
                .members()
                .map(|ms| ms.iter().map(|m| m.name.clone()).collect::<Vec<_>>())
        };
        assert_eq!(names("{ x: 1, y: 2 }"), Some(vec!["x".to_string(), "y".to_string()]));
        assert_eq!(names("Move { x: 1 }"), Some(vec!["x".to_string()]));
        assert_eq!(names("Move {}"), Some(vec![]));
        assert_eq!(names("Move"), None);
        assert_eq!(names("Move(1)"), None);
        assert_eq!(names("[1]"), None);
    }

    #[test]
    fn a_field_is_found_by_its_name() {
        let value = parse_one("Prefs { layout: Icons, start: \"/home\", start: \"/tmp\" }").unwrap();
        assert_eq!(value.field("layout").and_then(|v| v.tag()), Some("Icons"));
        assert_eq!(value.field("start").and_then(|v| v.as_str().ok()), Some("/home"));
        assert!(value.field("missing").is_none());
        assert!(parse_one("[1]").unwrap().field("layout").is_none());
    }

    #[test]
    fn a_required_field_is_found_or_says_why_not() {
        let value = parse_one("Prefs {\n  layout: Icons,\n  start: \"/home\",\n  start: \"/tmp\" }").unwrap();
        assert_eq!(value.require_field("layout").unwrap().tag(), Some("Icons"));
        assert_eq!(value.require_field("start").unwrap().as_str().unwrap(), "/home");
        let missing = value.require_field("missing").unwrap_err();
        assert_eq!(missing.message(), "Missing field missing in Prefs");
        assert_eq!(missing.pos(), Some(value.pos));
        let untagged = parse_one("{ x: 1 }").unwrap().require_field("y").unwrap_err();
        assert_eq!(untagged.message(), "Missing field y in record");
        let not_a_record = parse_one("\n  42").unwrap().require_field("x").unwrap_err();
        assert_eq!(not_a_record.message(), "Expected a record but found Nat");
        assert_eq!(not_a_record.pos().map(|p| (p.line, p.col)), Some((2, 3)));
        let tagged_tuple = parse_one("Prefs(1)").unwrap().require_field("x").unwrap_err();
        assert_eq!(tagged_tuple.message(), "Expected a record but found Prefs");
    }

    /// The message of the error of a conversion that fails.
    fn refused<T: std::fmt::Debug>(result: Result<T, crate::codec::Error>) -> String {
        result.unwrap_err().message().to_string()
    }

    #[test]
    fn a_string_is_its_text() {
        assert_eq!(parse_one("\"a\\nb\"").unwrap().as_str().unwrap(), "a\nb");
        assert_eq!(
            refused(parse_one("Follow").unwrap().as_str()),
            "Expected String but found Follow"
        );
        assert_eq!(
            refused(parse_one("42").unwrap().as_str()),
            "Expected String but found Nat"
        );
    }

    #[test]
    fn an_array_is_its_elements_tagged_or_not() {
        assert_eq!(parse_one("[1, 2]").unwrap().as_array().unwrap().len(), 2);
        assert_eq!(parse_one("Users[1]").unwrap().as_array().unwrap().len(), 1);
        assert_eq!(
            refused(parse_one("Users").unwrap().as_array()),
            "Expected an array but found Users"
        );
        assert_eq!(
            refused(parse_one("{ x: [1] }").unwrap().as_array()),
            "Expected an array but found a record"
        );
    }

    #[test]
    fn a_bool_is_true_or_false_by_either_name() {
        for (text, truth) in [
            ("true", true),
            ("True", true),
            ("constructo.prelude::True", true),
            ("false", false),
            ("False", false),
            ("constructo.prelude::False", false),
        ] {
            assert_eq!(parse_one(text).unwrap().as_bool().unwrap(), truth);
        }
        assert_eq!(
            refused(parse_one("Yes").unwrap().as_bool()),
            "Expected Bool but found Yes"
        );
        assert_eq!(
            refused(parse_one("other.project::True").unwrap().as_bool()),
            "Expected Bool but found other.project::True"
        );
        assert_eq!(
            refused(parse_one("True(1)").unwrap().as_bool()),
            "Expected Bool but found True"
        );
        assert_eq!(
            refused(parse_one("\"true\"").unwrap().as_bool()),
            "Expected Bool but found String"
        );
    }

    #[test]
    fn an_option_is_none_or_some_by_any_of_its_names() {
        for text in ["None", "null", "constructo.prelude::None", "constructo.prelude::null"] {
            assert_eq!(parse_one(text).unwrap().as_option().unwrap(), None, "{text}");
        }
        for text in ["Some(true)", "constructo.prelude::Some(true)"] {
            let value = parse_one(text).unwrap();
            assert_eq!(
                value.as_option().unwrap().map(|v| v.as_bool()),
                Some(Ok(true)),
                "{text}"
            );
        }
        let nested = parse_one("Some(Some(1))").unwrap();
        let inner = nested.as_option().unwrap().unwrap().as_option().unwrap().unwrap();
        assert_eq!(inner.as_u64(), Ok(1));
    }

    #[test]
    fn an_option_with_the_wrong_body_has_the_message_of_check() {
        for (text, message) in [
            ("Some()", "Constructor Some takes 1 value(s) but has 0"),
            ("Some(1, 2)", "Constructor Some takes 1 value(s) but has 2"),
            ("Some(x: 1)", "Unknown argument x in Some"),
            ("Some { x: 1 }", "Constructor Some takes a tuple"),
            ("Some[1]", "Constructor Some takes a tuple"),
            ("Some", "Constructor Some takes a tuple"),
            ("None(1)", "Constructor None takes no fields"),
            ("Maybe(1)", "Expected Option but found Maybe"),
            ("other.project::None", "Expected Option but found other.project::None"),
            ("1", "Expected Option but found Nat"),
            ("[1]", "Expected Option but found an array"),
        ] {
            assert_eq!(refused(parse_one(text).unwrap().as_option()), message, "{text}");
        }
    }

    #[test]
    fn a_number_is_read_with_widening_and_must_fit() {
        assert_eq!(parse_one("42").unwrap().as_u64().unwrap(), 42);
        assert_eq!(refused(parse_one("-1").unwrap().as_u64()), "Expected Nat but found Int");
        assert_eq!(
            refused(parse_one("18446744073709551616").unwrap().as_u64()),
            "The number 18446744073709551616 does not fit Nat"
        );
        assert_eq!(parse_one("-7").unwrap().as_i64().unwrap(), -7);
        assert_eq!(parse_one("7").unwrap().as_i64().unwrap(), 7);
        assert_eq!(
            refused(parse_one("1.5").unwrap().as_i64()),
            "Expected Int but found Float"
        );
        assert_eq!(parse_one("2.5").unwrap().as_f64().unwrap(), 2.5);
        assert_eq!(parse_one("-3").unwrap().as_f64().unwrap(), -3.0);
        assert_eq!(
            refused(parse_one("\"1\"").unwrap().as_f64()),
            "Expected Float but found String"
        );
    }

    /// The written text of a value, for comparing values whose positions differ, as those of a built value do.
    fn text(value: &super::Value) -> String {
        crate::codec::write_text(std::slice::from_ref(value))
    }

    #[test]
    fn a_field_can_be_changed_in_place() {
        let mut value = parse_one("Move { x: 1, y: 2 }").unwrap();
        *value.require_field_mut("y").unwrap() = crate::codec::nat(3);
        assert_eq!(text(&value), text(&parse_one("Move { x: 1, y: 3 }").unwrap()));
        let mut untagged = parse_one("{ x: 1 }").unwrap();
        *untagged.require_field_mut("x").unwrap() = crate::codec::string("one");
        assert_eq!(text(&untagged), text(&parse_one("{ x: \"one\" }").unwrap()));
    }

    #[test]
    fn a_field_to_change_has_the_errors_of_require_field() {
        for (text, name) in [("Move { x: 1 }", "y"), ("{ x: 1 }", "y"), ("Move", "x"), ("[1]", "x")] {
            let expected = parse_one(text).unwrap().require_field(name).unwrap_err().to_string();
            let found = parse_one(text)
                .unwrap()
                .require_field_mut(name)
                .unwrap_err()
                .to_string();
            assert_eq!(found, expected);
        }
    }

    #[test]
    fn an_array_can_be_changed_in_place_tagged_or_not() {
        let mut value = parse_one("[1, 2]").unwrap();
        value.as_array_mut().unwrap().push(crate::codec::nat(3));
        assert_eq!(text(&value), text(&parse_one("[1, 2, 3]").unwrap()));
        let mut tagged = parse_one("Users[u1, u2]").unwrap();
        tagged.as_array_mut().unwrap().remove(0);
        assert_eq!(text(&tagged), text(&parse_one("Users[u2]").unwrap()));
    }

    #[test]
    fn an_array_to_change_has_the_errors_of_as_array() {
        for text in ["1", "\"a\"", "{ x: 1 }", "Users", "Users(1)"] {
            let expected = parse_one(text).unwrap().as_array().unwrap_err().to_string();
            let found = parse_one(text).unwrap().as_array_mut().unwrap_err().to_string();
            assert_eq!(found, expected);
        }
    }
}
