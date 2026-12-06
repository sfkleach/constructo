# Adopting the Basic Types

The file of adoptions, which `constructo codegen --adopt=FILE_PATH` reads, lets
a program hold the values of a constructor or an enum in a Rust type of its own
(see [the spec](../../specs/adopt-file-format.md) and
[decision 55](../../decisions/0055-how-a-type-is-adopted-and-why-not-in-the-project-file.md)).
It cannot name a basic type: the types of the literals, `Nat`, `Int`, `Float`
and `String`, and now `Date`, `TimeOfDay`, `DateTime` and `OffsetDateTime`.

This task extends adoption to the basic types. The case that matters most is
the date and time types. The runtime has its own, which have no dependencies,
and a program that uses chrono, time or jiff wants its values in that library's
types. Adoption gives it them without the runtime depending on any of those
crates. It also gives a program whose library is not one of the three the same
route.

Named functions, rather than `From` impls, are needed anyway: Rust's orphan
rule forbids a program to write `impl From<temporal::Date> for
jiff::civil::Date`, since both types are foreign to it.

The term is "basic type", as the specs already have it, and not "base type".

## The shape

```toml
[rust.basic.Date]
type = "jiff::civil::Date"
from = "crate::adopt::date_from"
to = "crate::adopt::date_to"
```

```rust
pub fn date_from(date: constructo_runtime::temporal::Date) -> Result<jiff::civil::Date, String> { ... }
pub fn date_to(date: &jiff::civil::Date) -> Result<constructo_runtime::temporal::Date, String> { ... }
```

## What has been agreed

1. **An adoption is for the whole run.** Every use of `Date`, in every project
   of the run, is the adopted type. A program that wants only some uses
   adopted gives them a name in the declarations, as `enum Id = Id(Nat)`, and
   adopts that constructor, which is already possible.
2. **By default, the value goes through the type that would be generated.**
   The codec reads it as it does now, with widening, the range checks and the
   checks of a literal, and gives it to `from`: a `u64` for `Nat`, an `i64`
   for `Int`, an `f64` for `Float`, a `String` for `String`, and the types of
   the runtime's `temporal` module for the dates and times. `to` gives the same
   back. This is how a whole enum is adopted, through the generated enum.
3. **An optional key, `via = "text"`,** makes `from` take the text of the
   literal as it was written, after its escapes have been applied, and `to`
   give text back, which is then checked as a literal of the type. It is there
   for adoptions that the type in between would spoil: a `Float` as an exact
   decimal, such as `rust_decimal::Decimal`, which needs the scale of `1.50`
   and which an `f64` would round, or a `Nat` as a big integer, which a `u64`
   could not hold. It applies to the dates and times as well as the numbers.
   - `from` also gets the value read as the type in between, as an `Option`,
     so `(String, Option<constructo_runtime::temporal::Date>)` for a `Date`.
     `None` says that the value could not be converted to that type, as a
     `Nat` too big for a `u64`. It is an `Option` for every basic type, even
     those whose literals always convert, so that the rule is the same for
     all. A program never has to read Constructo's syntax for a date, such as
     TOML's lower-case `t` or the space, to get at its parts.
   - The escapes are applied because a program must never redo the codec's
     reading of the syntax. Code that did would be coupled to ours in a way
     that nothing could check. This matters for the dates and times too, whose
     text is an ordinary string and may hold escapes.
   - `via = "text"` is allowed on a `String`. Its text, with the escapes
     applied, is the value itself, so it adds nothing, but it takes nothing
     away, and every basic type then has the same keys.
4. **Refusals are those of the other adoptions:** a refusal of `from` is an
   error of reading at the value, and a refusal of `to` is an error of writing,
   with the path of the value.
5. **A default is made by `from` from the default of the basic type,** as
   `from(0)` for a `Nat`, and its refusal is reported where the argument is
   left out. The dates and times have no default, which the work on defaults
   may change.
6. **A constructor sees the adopted type.** An adopted constructor that has a
   `Date` field gets the adopted type in its arguments, since a field has the
   Rust type that it would have in the generated `struct`.

## New rules and errors

- **A primitive type can be named bare,** as `type = "u32"`, and is written as
  `::std::primitive::u32`. Today it would be written as `::u32`, the path of a
  crate. Adopting `Nat` as `u32` and `Float` as `f32` is likely to be common.
- **A basic type cannot be adopted as a type that already has the codec's
  impls,** such as `Int` as `u64`, which is the type of `Nat`. Two basic types
  adopted as one type, or a basic type and an enum adopted as one type, are
  errors, as two enums are today. Bare primitives and their full paths must
  compare as the same.
- **A name that is not a basic type is an error,** with a message that lists
  them. `Bool` and `Option` remain Rust's own, and are not basic types.

## Open questions

- **Whether `to` gives text alone under `via = "text"`,** or may give the
  value of the type in between instead, which would spare a program writing
  Constructo's syntax.
- **How strict the text from `to` is.** An `Int` is written with a sign, as
  `+5`. Whether `to` must give the sign, or the codec adds it, needs deciding.
- **What the generated code does with the impls of the type that is replaced,**
  such as those for `u64` when `Nat` is adopted: keep them, since they are
  harmless and may be used directly, or leave them out.
- **The interaction with the work on defaults,** in particular whether the file
  of adoptions can give a default for a type that has none.
