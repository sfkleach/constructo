# 0064 - A date or time is written as a type name and a string, 2026-12-08

## Issue

The four types of decision 63 need literals. Programming languages have no settled syntax for dates, and the common
one is a string of some kind. The questions were how a literal is marked as a date and not a string, which text it
holds, and the cases that the standards leave to the implementation.

This is a **Leap**, recorded after the code, from the task document
`docs/tasks/done/2026-12-03-date-time-literals/date-time-literals.md`. The notation is the "fenced" string of the
[Monogram project](https://github.com/monogram-project/monogram), and the text is TOML's.

## Factors

- A bare date such as `2026-12-03` would take the syntax of numbers and of names in new directions, and a value's
  type must be known from its text, as a number's is.
- TOML, a format that people already write by hand, has the four forms of decision 63, with the text of RFC 3339, and
  leaves several cases to each implementation. A checker cannot leave them open.
- The codec writes back what it reads, and a value must not change silently.
- The Rust date libraries hold nanoseconds, and disagree about leap seconds.

## Decision

**A literal is the name of the type, an `@` and a string,** as `Date@"2026-12-03"`, with no space anywhere. The
string is read as any string is, and its text must then be a value of the named type, by the rules of TOML 1.1.0:

- a date is `YYYY-MM-DD`;
- a time is `HH:MM`, `HH:MM:SS` or `HH:MM:SS.fraction`, and seconds that are left out are `:00`;
- a date-time is a date, a `T` and a time;
- an offset date-time is a date-time followed by `Z`, `+HH:MM` or `-HH:MM`, with the colon required.

**The cases that TOML leaves open are settled:**

1. A date or time that does not exist, such as Feb 30, Feb 29 outside a leap year, hour 24 or minute 60, is an error.
2. A fraction has at most 9 digits, and more are an error. TOML truncates them, which would change the value without
   a word, so the codec could not write back what it read.
3. A leap second, `:60`, is an error. The libraries disagree about it, an offset date-time at `:60` has no single
   instant, and leap seconds are due to be abolished by 2035. Rejecting it can be relaxed later, and accepting it could
   not be withdrawn.
4. A lower-case `t` or `z`, or a space in place of the `T`, is accepted, as TOML accepts it. Inside the quotes it
   cannot be ambiguous.
5. The offset `-00:00` is accepted and means `Z`. RFC 3339 gives it the meaning "the offset is unknown", which no Rust
   type can keep.
6. A year has exactly four digits, 0000 to 9999. Wider years can be added later without breaking anything.

**A malformed literal is an error of the syntax,** found by the lexer, and not an error of the types, as `-1..3` is
not a `Float`. So a `Value` never holds an invalid date. **The `@` after any other name is an error**, `Unknown literal
type Foo`, and is reserved for the language, so the notation can be used for other types that are written as a short
string. The name cannot be qualified, for now.

**The text is kept as it was written** in the untyped `Value`, and in the exact formats of `convert`, as the text of a
number is. Where the value is all there is, as in the generated code and `json-typed`, it is written in a canonical
form: `T` and `Z` in upper case, the seconds always, a fraction with the fewest digits that are exact and none if it is
zero, and an offset of zero as `Z`. The seconds are always written so that the output needs only TOML 1.0.0.

## Consequences

- A date reads as what it is, and an editor or a reader who has not seen Constructo can guess it.
- The `@` notation is open to other types, such as a duration or a UUID, without new syntax.
- Every literal is checked as it is read, so the checker, `convert` and the runtime all refuse the same texts with
  the same messages.
- Where Constructo breaks with TOML, on fractions and leap seconds, a file that TOML accepts may be refused. Each was
  chosen so that it can be relaxed later.
