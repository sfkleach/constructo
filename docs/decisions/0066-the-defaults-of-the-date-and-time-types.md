# 0066 - The defaults of the date and time types, 2026-12-08

> Amended by [decision 72](0072-a-part-of-a-constructor-is-mandatory-unless-it-is-marked-optional.md):
> an optional part of a type that has no default is an error
> where it is declared, and not where it is left out.

## Issue

An argument that is left out takes the default of its type, as
[decision 18](0018-an-omitted-named-argument-takes-the-default-of-its-type.md) says, and every basic type had one: `0`,
`0.0` and `""`. The question was which defaults the four types of decision 63 have, if any.

This is a **Leap**, recorded after the code. An earlier draft gave none of the four a default, on the ground that a
default cannot be told from the same value given on purpose. That reason was rejected.

## Factors

- That a default cannot be told from the same value given on purpose is the whole point of a default, so it is no
  reason to refuse one.
- An argument is left out by mistake as easily as on purpose, so a default should be the value that does the least
  harm when it was not meant: the least change. That is why `0`, the additive zero, is the default of a `Nat`.
- The codec asks every type for a default, such as the `T` of an `Option<T>`, so a type that has none still needs an
  impl of `DefaultValue`, which gives an error.

## Decision

**A `TimeOfDay` has midnight, `00:00:00`, as its default.** It is the start of the day, which leaves the most room for
the time to be advanced without crossing into the next day.

**A `Date`, a `DateTime` and an `OffsetDateTime` have no default.** No date is a least change: `0000-01-01` is a real
date that nobody means, and `1970-01-01` is the Unix epoch, which means nothing to a calendar. Any choice would be a
date that a reader could act on. So leaving out an argument of one of these types is an error where it is left out,
`Type Date has no default value`, as it is for a recursive type. A date that may be absent is written `Date?`, whose
default is `None`.

The same holds in the checker, in `convert --to=json-typed` and in the generated code, whose `DefaultValue` impl for
`TimeOfDay` gives `TimeOfDay::MIDNIGHT`, and for the other three the error. An adopted basic type's default is made by
its function `from` from the literal of the default, so an adopted `Date` has none either.

## Consequences

- A schema that wants a date to be optional says so with `Date?`, and the data shows it.
- A file that leaves out a date by mistake is refused, rather than given a date that someone might act on.
- Whether the file of adoptions can give a default for a type that has none, such as a program's own idea of "today",
  is left open, for the work on defaults.
