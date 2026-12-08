# 0063 - There are four date and time types, 2026-12-08

## Issue

Dates and times are common in configuration files and in messages, and Constructo had no way to write one but as a
string, which the checker could not check and the generated code could not give a type. The question was which date
and time types to add as basic types, as `Nat` is one, and what they are called.

This is a **Fork**, recorded after the code, from the task document
`docs/tasks/done/2026-12-03-date-time-literals/date-time-literals.md`.

## Factors

- TOML, whose text for dates the literals follow, as decision 64 says, has four forms: a local date, a local time, a
  local date-time and an offset date-time.
- A local date-time is not an instant until someone picks a zone, so it cannot be ordered against an offset date-time.
  A field for a moment, such as a time stamp, has to be able to require the offset.
- Every Rust date library keeps a local date-time and an offset date-time apart.
- A zoned date-time, such as one in `Europe/London`, gets its instant from the IANA time zone database, so two checkers
  with different copies of it could order the same values differently.
- A type of a schema called `Date` or `Time` is likely, and a basic type's name is reserved.

## Options and Outcome

1. **Four types,** one for each form of TOML: `Date`, `TimeOfDay`, `DateTime` and `OffsetDateTime`.
2. **One type of date and time,** with optional parts.
3. **Four types and a zoned date-time.**

Option 1 was chosen, with the names above.

## Decision

**There are four basic types, one for each form,** because each pair of them differs in what it means and how it is
ordered:

- `Date@"2026-12-03"`, a local date;
- `TimeOfDay@"14:30:00"`, a local time;
- `DateTime@"2026-12-03T14:30:00"`, a local date-time;
- `OffsetDateTime@"2026-12-03T14:30:00Z"`, an offset date-time.

**They are basic types,** resolved and reserved as `Nat` is: none of them can be the name of a type, a constructor or
a type parameter, or be qualified. There is no widening between them, so a `Date` is not a `DateTime` at midnight.

**The time is called `TimeOfDay` and not `Time`,** to distinguish it from time as an ordinary linear quantity. A
`TimeOfDay` is a position on the cycle of a day, which wraps round at midnight, and not a point or a span on a line
that goes on for ever.

**Equality and ordering.** An `OffsetDateTime` is an instant together with the offset it was written in, so
`…14:30:00+01:00` and `…13:30:00Z` are equal and compare by the instant, and each keeps its offset, as chrono's
`DateTime<FixedOffset>` and time's `OffsetDateTime` do. The other three compare their fields.

## Pros and Cons of Options

### Option 1, four types

- Pros: each type means one thing, so a field can require exactly what it needs, and each is ordered. It is what TOML
  and the Rust libraries have.
- Cons: four names are reserved, which breaks any schema that declares one of them.

### Option 2, one type

- Pros: one name, and one set of rules.
- Cons: a field could not require an offset, and two values of the type might have no order. The generated code would
  need a type that no Rust library has.

### Option 3, with a zoned date-time

- Pros: a time in a named zone is what a calendar entry often means.
- Cons: its instant depends on a database that changes, so the checker's answers would depend on its copy. It can be
  added later, under a fifth name, without changing these four.

## Consequences

- The four names are reserved, so a schema that declares its own `Date` or `TimeOfDay` must be renamed, and `ValueKind`
  in the runtime gains four variants. Both break existing code, so the release is 0.2.0 and not 0.1.4.
- A zoned date-time is left out, and can come later without breaking these.
- The defaults of the four types are decision 66, their text decision 64, and their Rust types decision 65.
