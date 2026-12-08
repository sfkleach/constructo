# 0065 - The runtime has its own date and time types, 2026-12-08

## Issue

The generated code and the untyped `Value` need Rust types for the four types of decision 63. Rust's standard library
has no calendar types, and there are three common crates: chrono, time and jiff, of which only jiff has reached 1.0.
The question was which types the runtime uses, and how a program that uses one of the crates gets its values in that
crate's types.

This is a **Fork**, recorded after the code. Conversions to and from the three crates, each behind a Cargo feature of
the runtime, were written, in the commit "Convert the date and time types to and from chrono, jiff and time" of the
0.2.0 branch, and then removed, in favour of the adoption of basic types of
[decision 62](0062-a-basic-type-is-adopted-through-a-literal.md).

## Factors

- The runtime has no dependencies, and a program that uses it should not get a date library that it did not choose.
- The checker and the runtime need only a little of what a date library does: parsing and writing the text, checking
  the fields, and ordering, which for an `OffsetDateTime` needs only the arithmetic that turns a date into a day
  number. The arithmetic of queries is in the checker, which is not the runtime.
- A program usually has one of the crates already, and wants its values in those types and not in the runtime's.
- Rust's orphan rule forbids a program to write `impl From<temporal::Date> for jiff::civil::Date`, since both types
  are foreign to it.

## Options and Outcome

1. **The runtime depends on one crate,** such as jiff, and the generated code uses its types.
2. **The runtime has its own types, with conversions to the three crates,** each behind a feature, off by default.
3. **The runtime has its own types, and a program adopts the basic type** to get the values in a crate's types.

Option 3 was chosen.

## Decision

**The runtime has four types of its own,** `Date`, `TimeOfDay`, `DateTime` and `OffsetDateTime`, in its module
`temporal`, written by hand with no dependencies. They parse and write the text, check the fields, and compare and
order the values, and their fields are public accessors, as `year()` and `hour()`. The generated code uses them, and
the untyped `ValueKind` has a variant for each, which holds the text as it was written and the parsed value.

**A program that wants a crate's types adopts the basic type,** as `[rust.basic.Date]`, with functions that meet the
codec at a `Literal`, as decision 62 says. The functions are the program's, so they can convert to any crate, and to
no crate.

## Pros and Cons of Options

### Option 1, depend on one crate

- Pros: the values are in a real library's types, with all its arithmetic.
- Cons: every program gets that crate, whichever it uses itself, and the runtime's API follows the crate's versions.
  A program that uses another crate converts every value by hand, and cannot write the `From` impls.

### Option 2, conversions behind features

- Pros: a program that uses one of the three gets conversions by turning on a feature.
- Cons: the runtime has to follow three crates' versions, and their breaking changes are its own. Only those three are
  served, and a program still holds the runtime's types in its generated structs, converting at every use.

### Option 3, adoption

- Pros: the runtime has no dependencies, the generated structs hold the program's own types, and any library is
  served the same way.
- Cons: a program writes two short functions for each type it adopts, where a feature would have given them.

## Consequences

- The runtime stays free of dependencies, and its date types are small and stable.
- `ValueKind` gains four variants, which breaks code that matches on it exhaustively. It is not made
  `#[non_exhaustive]`, and the break is in the CHANGELOG.
- The functions that a program writes to adopt a date type for one of the crates are the obvious place for a tutorial
  or a published example.
