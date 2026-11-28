# 0058 - A value has accessors for reading it untyped, 2026-11-28

## Issue

A program that reads Constructo without generated code gets a tree of `Value`s from `codec::parse`. To reach a field
of `Preferences { layout: Icons }` it had to `match` on `ValueKind::Tagged`, then on `Some(TaggedBody::Record(..))`,
and then search the members by name; a string, a list or a number needed a `match` of its own, and a number then had
to be parsed from its text. Lesson 02 of the tutorial, which reads a preferences file this way, needed five helper
functions of its own before it could do anything useful, and most of its code was this unpacking rather than the
checks that are the point of the lesson.

This is a **Leap**, reached in steps while writing the lesson. A method `field` on `TaggedBody` was suggested first,
and was set aside: only one variant of `TaggedBody` has fields, an untagged record has them too, and reaching a
`TaggedBody` already needs the `match` that the method was meant to save. Accessors on `Value` that returned
`Option`, as `serde_json::Value`'s do, came next, and were changed to return `Result` for the reasons below.

## Factors

- A reader of untyped data wants to say what it expects and stop at the first thing that is not, with a message that
  says what and where. `?` on an `Option` does not compile in a function that returns a `Result`, so with `Option`
  accessors every caller writes its own function to turn `None` into an error.
- `None` cannot say why. A missing field and a value that is not a record are different mistakes; a number can be of
  the wrong kind or too large for the type. The runtime knows which, and the caller would have to work it out again.
- Every value has a position, and `codec::Error` already carries one, with messages in the words of `check`:
  `codec::expected` gives `Expected String but found Nat`, and `codec::read_nat`, `read_int` and `read_float` read the
  text of a number and say when it does not fit. `parse_one` returns the same type.
- The runtime is the syntax layer, so it knows tags but not types. `Bool` is defined by the prelude, and `true` and
  `false` are its consts for `True` and `False`.

## Decision

**Lookups give an `Option`.** They answer "is it there?", for which `None` is an ordinary answer:

- `tag()`: the name of a tagged value, whatever follows it, which may be a reference to a const such as `true`.
- `members()`: the members of a record, untagged as in `{ x: 1 }` or tagged as in `Move { x: 1 }`.
- `field(name)`: the value of the first member with that name, of a record as for `members`.

**`require_field` and the `as_` conversions give a `Result<_, codec::Error>`.** They say what the reader expects, and
the error is at the value, in the words of `check`:

- `require_field(name)`: as `field`, or `Missing field layout in Preferences` (`in record` for an untagged record),
  or `Expected a record but found Nat`. It is not called `expect_field`, because `expect` in Rust suggests a panic.
- `as_str()`: the text of a string.
- `as_array()`: the elements of an array, untagged as in `[1, 2]` or tagged as in `Users[u1, u2]`.
- `as_bool()`: `true` for `True`, `true` or `constructo.prelude::True`, and `false` for `False`, `false` or
  `constructo.prelude::False`. The full names are those that a codec writes with `Names::Full`; a name through a
  group, such as `prelude::True`, depends on a project-file that the runtime does not read, and is refused.
- `as_u64()`, `as_i64()` and `as_f64()`: a `Nat`, an `Int` and a `Float`, which are the Rust types that `codegen`
  maps them to. `as_i64` widens a `Nat`, and `as_f64` a `Nat` or an `Int`, as `check` does where widening is allowed.

So the rule is that `as_` is a conversion that can fail and says why. A reader who wants an `Option` from one writes
`.ok()`.

A tagged record and a tagged array count as a record and an array, because a reader who has already checked the tag
wants the contents, and one who has not can call `tag()`.

## Consequences

- An untyped reader reaches the data with `?` alone, as in `prefs.require_field("show_hidden")?.as_bool()?`, and its
  messages are those of `check`. Lesson 02 needs one helper of its own, which checks a tag against the names that the
  types file allows; that duplication, and that an unknown field goes unnoticed, are what the lesson then shows the
  types to fix.
- The accessors depart from `serde_json::Value`, whose `as_` accessors give `Option`. That convention suits a format
  without positions, where there is nothing more to say than `None`.
- `as_bool` puts a little of the prelude into the syntax layer: it knows the six names. That is a deliberate
  exception, because a `Bool` is too common for every reader to work out that `true` is a const for `True`. The
  names are accepted even when the prelude is not loaded, as with `check --no-prelude`, where `True` would be
  unknown. No other type of the prelude, such as `Option`, has an accessor.
- There are no accessors for narrower numbers, such as `as_u32`. Each one is cheap, but there would be a family of
  them, and `u32::try_from` on the result of `as_u64` loses the position. If a reader needs them, generic
  `as_nat::<T>()` and `as_int::<T>()`, by way of `TryFrom`, would cover them all.
- `field` and `require_field` do not report a duplicate member, as `codec::fields` does for generated code; they
  find the first. An untyped reader that cares has `members()`.
- The accessors are an addition to the API of `constructo-runtime`, and break nothing, so they are released in a
  patch version, 0.1.1, with `constructo`, as Cargo's rules for a version before 1.0 allow. A program that depends
  on `0.1` gets them with `cargo update`, and generated code, which names `0.1`, is unchanged. Lesson 02 uses them,
  so it depends on 0.1.1.
