# Task: Implement TimeOfDay, Date and DateTime Literals

## Objective

Times, Dates and DateTimes are important values to represent both in configuration
files and in on-the-wire messages. There is no settled syntax for date-literals
in modern programming languages but perhaps one of the commonest arrangements
is to utilise some form of extended use of string-syntax.

In this we borrow the Monogram-project's syntax for "fenced" strings and we
deliberately support the 4 time/date formats that TOML supports:

- `TimeOfDay@"14:30:00"` Local time
- `Date@"2026-12-03"` Local date
- `DateTime@"2026-12-03T14:30:00"` Local date time
- `OffsetDateTime@"2026-12-03T14:30:00Z"` Offset date time

The general pattern is `TYPENAME@"VALUE_AS_TEXT"`, where the TYPENAME is a
built-in type, which may be used in type expressions. And this notation is
deliberately designed so it could cover other types that can be conveniently
expressed as a short string.

Just like Nat, Int, Float and String, these four new types are available
without any additional declaration.

## Decisions so far

### Four types

There are four types, one for each form, because each pair of them differs in
what it means and how it is ordered:

- `TimeOfDay@"14:30:00"`, a local time.
- `Date@"2026-12-03"`, a local date.
- `DateTime@"2026-12-03T14:30:00"`, a local date-time.
- `OffsetDateTime@"2026-12-03T14:30:00Z"`, an offset date-time.

A local date-time and an offset date-time are not one type. A local date-time is
not an instant until someone picks a zone, so there is no ordering between the
two. A field for a moment, such as a time stamp, needs to be able to require
the offset. And every Rust date library keeps them apart.

Zoned date-times, such as `[Europe/London]`, are left out. Their instant depends
on the IANA time zone database, so two checkers with different copies of it
could order the same values differently.

### The text: TOML 1.1.0

The text of each form follows TOML 1.1.0, which takes it from RFC 3339:

- A date is `YYYY-MM-DD`.
- A time is `HH:MM`, `HH:MM:SS` or `HH:MM:SS.fraction`. Seconds may be left
  out, as TOML 1.1.0 allows, and are then `:00`.
- A date-time is a date, a `T` and a time.
- An offset date-time is a date-time followed by `Z` or `+HH:MM` or `-HH:MM`,
  with the colon required.

TOML leaves the meaning of the text to each implementation in several places. A
checker cannot leave those open, so we settle them:

1. **Invalid dates and times are errors.** That includes Feb 30, Feb 29 outside
   a leap year, hour 24 and minute 60.
2. **A fraction has at most 9 digits** (nanoseconds), and more digits are an
   error. This breaks with TOML, which truncates the extra digits. Truncating
   would change the value silently, so the codec could not write back what it
   read. Nanoseconds is what the Rust date libraries hold.
3. **A leap second, `:60`, is an error.** The Rust date libraries disagree about
   it, an offset date-time at `:60` has no single instant, and leap seconds are
   due to be abolished by 2035. Rejecting it can be relaxed later, while
   accepting it could not be withdrawn.
4. **A lower-case `t` or `z`, or a space in place of `T`, is accepted**, as
   TOML accepts it. The canonical `T` and `Z` are always written. Inside the
   quotes after a type name these cannot be ambiguous.
5. **The offset `-00:00` is accepted and means the same as `Z`.** RFC 3339 gives
   it the meaning "the offset is unknown", but no Rust type can keep that
   distinction.
6. **A year has exactly four digits, 0000 to 9999**, as in TOML and RFC 3339.
   Wider years can be added later without breaking anything.

### How errors are reported

A malformed or invalid literal is an error in the syntax, not in the types, just
as `-1..3` is not a `Float`. Ideally the lexer rejects it, as an error in
tokenising. It may be an error in parsing instead, if that is simpler to code.

### The type names

`TimeOfDay`, `Date`, `DateTime` and `OffsetDateTime` are resolved like the other
basic types, such as `Nat`.
They are reserved exactly as `Nat` is, since they are another kind of literal
value: none of them can be the name of a type, a constructor, or a project's
declared or renamed name. A schema that defines its own `Date` or `TimeOfDay` has to
be changed, which goes in the CHANGELOG as a breaking change.

### Equality and ordering

An `OffsetDateTime` is an instant, together with the offset it was written in.
`OffsetDateTime@"2026-12-03T14:30:00+01:00"` and
`OffsetDateTime@"2026-12-03T13:30:00Z"` are two spellings of the same instant,
so they are equal, and equality and ordering compare the instant alone. The
offset is kept, so that each is written back with its own. This is what both
chrono's `DateTime<FixedOffset>` and time's `OffsetDateTime` do.

`TimeOfDay`, `Date` and `DateTime` have no offset, so equality and ordering compare
their fields.

### Writing

With types, in the generated codec, the value is a Rust date type and its
spelling is gone, so it is written in a canonical form:

- `T` and `Z` are in upper case.
- Seconds are always written, even when the text that was read left them out.
  Writing the shortest form would make the output need TOML 1.1.0 rather than
  1.0.0.
- A fraction that is zero is left out. Any other fraction has the fewest digits
  that are exact, so `.500` is written `.5`.
- An offset of zero is written `Z`, however it was read. Any other offset is
  written as it was.

Without types, the runtime's `Value` keeps the text as written, as it does for
numbers, alongside the parsed value. So a tool that only passes values through
changes nothing. Since the lexer parses the literal completely, a malformed
literal never reaches a `Value`.

### The notation

- No whitespace is allowed anywhere in `Date@"2026-12-03"`. Whether the lexer
  reads it as one token or several is a matter of implementation.
- The quotes are the ordinary string syntax, used as an envelope. The string is
  read as any string is, and its text must then be a valid date or time of the
  named type, or it is rejected at once.
- The name cannot be qualified, for now.
- `@` after a name is reserved for the language. `Foo@"…"`, for any name other
  than the four, is an error.

### The Rust types

Rust's standard library has no calendar types, and there are three common
crates, chrono, time and jiff, of which only jiff has reached 1.0. So the
runtime has four types of its own, `Date`, `TimeOfDay`, `DateTime` and
`OffsetDateTime`, which the generated code uses. They are written by hand, with
no dependency: they parse and write the text, check the fields, and order the
values, which for an `OffsetDateTime` needs only the arithmetic that turns a
date into a day number. So the runtime depends on none of those crates, or on
any one notation for dates. A program that wants one of them converts the
fields, which are public accessors.

The four types are in a module of the runtime called `temporal`.

### The untyped Value

`ValueKind` gets four variants, each with the text and the parsed value:

```rust
/// A date literal, such as `Date@"2026-12-03"`.
Date { text: String, value: temporal::Date },
/// A time literal, such as `TimeOfDay@"14:30:00"`.
TimeOfDay { text: String, value: temporal::TimeOfDay },
/// A date-time literal, such as `DateTime@"2026-12-03T14:30:00"`.
DateTime { text: String, value: temporal::DateTime },
/// An offset date-time literal, such as `OffsetDateTime@"2026-12-03T14:30:00Z"`.
OffsetDateTime { text: String, value: temporal::OffsetDateTime },
```

- `text` is the decoded content of the string, not the envelope, so
  `Date@"2026-12-03"` keeps `2026-12-03`. Written without types, the value
  is `Date@"` and the text and `"`.
- There are four accessors, `as_date()`, `as_time_of_day()`, `as_date_time()` and
  `as_offset_date_time()`. They return the value by copy, and their errors read
  "Expected Date but found …", as the other accessors' do.
- Equality of `Value`s stays about syntax, as it is for numbers: `Float("1.0")`
  and `Float("1.00")` are already unequal. So `…14:30:00+01:00` and
  `…13:30:00Z` are unequal `Value`s, though they are equal typed values. The
  doc comment on `ValueKind` says so.
- `ValueKind` does not become `#[non_exhaustive]`. Adding the variants is a
  breaking change, which goes in the CHANGELOG.

### Converting

Each format of `constructo convert` follows its own rules:

| Format       | `Date@"2026-12-03"`          | `OffsetDateTime@"2026-12-03t14:30+01:00"`            |
|--------------|------------------------------|------------------------------------------------------|
| `json-exact` | `{"date": "2026-12-03"}`     | `{"offset_date_time": "2026-12-03t14:30+01:00"}`     |
| `xml`        | `<date value="2026-12-03"/>` | `<offset-date-time value="2026-12-03t14:30+01:00"/>` |
| `json-typed` | `"2026-12-03"`               | `"2026-12-03T14:30:00+01:00"`                        |

- `json-exact` and `xml` keep the text as written, as they do for numbers,
  since they exist to be read back as the same `Value`. Writing the canonical
  form in them would lose what the literal had. The keys of `json-exact` are
  `date`, `time_of_day`, `date_time` and `offset_date_time`, and the elements of
  `xml` are `date`, `time-of-day`, `date-time` and `offset-date-time`.
- `json-typed` writes a JSON string in the canonical form of "Writing", which is
  the RFC 3339 string that serde gives for the types of chrono, time and jiff.
- Read back from `json-exact` or `xml`, the text must be valid for its kind, or
  it is an error at its place. Read back from `json-typed`, a JSON string in a
  slot of one of the four types is read with the rules of the literal, so every
  spelling that the literal accepts is accepted.

### Defaults

That a default cannot be told from the same value given on purpose is the whole
point of a default, so it is no reason to refuse one. What matters is that an
argument is left out by mistake as easily as on purpose, so a default should be
the value that does the least harm when it was not meant: the least change.
That is why `0`, the additive zero, is the default of a `Nat`.

- **A `TimeOfDay` has midnight, `00:00:00`, as its default.** It is the start
  of the day, which leaves the most room for the time to be advanced without
  crossing into the next day.
- **A `Date`, a `DateTime` and an `OffsetDateTime` have no default.** No date
  is a least change: `0000-01-01` is a real date that nobody means, and
  `1970-01-01` is the Unix epoch, which means nothing to a calendar. Any choice
  would be a date that a reader could act on. So leaving out an argument of one
  of these types is an error where it is left out, `Type Date has no default
  value`, as it is for a recursive type. A date that may be absent is written
  `Date?`, whose default is `None`.

In the generated code, the four implement `DefaultValue`. The impl for
`TimeOfDay` gives `TimeOfDay::MIDNIGHT`, and those for the other three give the
error above, as the impl of a recursive type does. They cannot go without one,
because the codec asks it of every type, such as the `T` of an `Option<T>`.

### Queries

`constructo query` gets the four types as follows:

1. **Literals.** `Date@"2026-12-03"` and the others can be written in a query
   and in a `match` pattern, with the same rules as in data.
2. **Comparison.** `==`, `!=`, `<`, `<=`, `>` and `>=` work between two values
   of the same kind, by value, as numbers do. An `OffsetDateTime` compares by
   its instant, so `…14:30+01:00 == …13:30Z` is true. Comparing two kinds, such
   as a `Date` with a `DateTime`, is an error, as a `Nat` with a `Float` is, and
   where the types are known the query is refused before it runs.
3. **Parts**, as methods: `year()`, `month()` and `day()` on the kinds with a
   date; `hour()`, `minute()`, `second()` and `nanosecond()` on the kinds with a
   time, all `Nat`; `date()` and `time()`, which take a `DateTime` or
   `OffsetDateTime` apart; and `offset_minutes()`, an `Int`, on an
   `OffsetDateTime`. They are methods and not fields, since a date is not a
   record and cannot be `update`d part by part.
4. **Arithmetic**, as methods that each take an `Int`, where a negative one
   subtracts: `add_years`, `add_months`, `add_weeks`, `add_days`, `add_hours`,
   `add_minutes`, `add_seconds` and `add_nanoseconds`.
   - `Date` has years to days, `TimeOfDay` has hours to nanoseconds, and `DateTime`
     and `OffsetDateTime` have all of them. On an `OffsetDateTime` a day is
     always 24 hours, since the offset is fixed and there is no daylight saving.
   - Months and years clamp to the end of the month, as chrono and jiff do:
     `Date@"2026-01-31".add_months(1)` is `2026-02-28`, and a year after Feb 29
     is Feb 28. So `add_months(1).add_months(-1)` does not always come back to
     where it started, and the spec says so.
   - Arithmetic on an `OffsetDateTime` works on its local fields, the ones that
     are written, and keeps the offset. So `add_months` clamps to the month
     ends of the local date, not of the date in UTC.
   - A `TimeOfDay` wraps round midnight: `TimeOfDay@"23:00:00".add_hours(2)` is
     `01:00:00`.
   - A result outside the years 0000 to 9999 is an error at that value.
5. **Differences.** `days_since(other)`, an `Int`, on a `Date`, and
   `seconds_since(other)`, an `Int`, on a `DateTime` or an `OffsetDateTime`,
   between two values of the same kind. An `OffsetDateTime` uses its instant.
   A part of a second is truncated toward zero, so a difference of 1.5 seconds
   is `+1` one way round and `-1` the other, and `a.seconds_since(b)` is always
   the negative of `b.seconds_since(a)`.
