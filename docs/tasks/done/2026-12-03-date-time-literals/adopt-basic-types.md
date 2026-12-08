# Adopting the Basic Types

The file of adoptions, which `constructo codegen --adopt=FILE_PATH` reads, lets
a program hold the values of a constructor or an enum in a Rust type of its own
(see [the spec](../../../specs/adopt-file-format.md) and
[decision 55](../../../decisions/0055-how-a-type-is-adopted-and-why-not-in-the-project-file.md)).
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
use constructo_runtime::literal::{kind, Literal};

pub fn date_from(date: &Literal<kind::Date>) -> Result<jiff::civil::Date, String> { ... }
pub fn date_to(date: &jiff::civil::Date) -> Result<Literal<'static, kind::Date>, String> { ... }
```

## What has been agreed

1. **An adoption is for the whole run.** Every use of `Date`, in every project
   of the run, is the adopted type. A program that wants only some uses
   adopted gives them a name in the declarations, as `enum Id = Id(Nat)`, and
   adopts that constructor, which is already possible.
2. **The functions meet the codec at a `Literal<K>`,** of the runtime's
   module `literal`, where `K` is the marker of the basic type, as
   `kind::Date`. A literal holds the whole of the value, as its text, and not
   only what fits a Rust type: a `Nat` of any size, and a `Float` with its
   exact digits, such as the scale of `1.50` that `rust_decimal::Decimal`
   needs. An earlier design gave the functions the narrow Rust type, a `u64`
   or an `f64`. That was a mistake, since it made `to` write into a
   representation narrower than Constructo's values, and a decimal or a big
   integer could not have been written at all.
   - **`from` takes `&Literal<K>`,** which has two accessors: `text()`, the
     text as it was written, with the escapes of a string applied, and
     `value()`, the value in the narrow Rust type as an `Option`, which is
     `None` where it does not fit, as a `Nat` too big for a `u64`. A program
     never has to read Constructo's syntax, such as TOML's lower-case `t` in
     a date, to get at the parts of a value: the value is there already. The
     escapes are applied because a program must never redo the codec's
     reading of the syntax, which would couple its code to ours in a way
     that nothing could check.
   - **`to` returns a `Literal<'static, K>`,** which it builds either from the
     narrow Rust value, as `Literal::<kind::Nat>::new(5)`, which cannot be
     invalid, or from text, as `Literal::<kind::Float>::from_text("1.50")`,
     which is checked by the rules of the reader. Since `K` is in the type,
     Rust checks that `to` gives a literal of the right type.
   - A literal that is read borrows its text from the value, so reading one
     copies nothing, and `value()` parses only when it is called.
   - **A number or a string is written with its text, and a date or a time in
     its canonical form.** The text of a number may hold more than its narrow
     value, such as the scale of `1.50`, but the value of a date or a time is
     the whole of it, so its canonical form loses nothing, and adopting a date
     type does not change how files are written: `to` may give
     `from_text("07:00")`, and it is written `07:00:00`, as the codec writes
     a `TimeOfDay` that is not adopted.
   - There is no key `via`, which an earlier design had for choosing between
     the narrow type and the text. Every function gets both.
3. **Widening is the codec's.** A `Nat` read where an `Int` is expected is a
   `Literal<kind::Int>`, whose text is still `5`, and is written as `+5`. A
   program widens a literal that it makes with `.into()`, as
   `Literal<kind::Nat>` into `Literal<kind::Int>`, which gives the text of the
   wider type with the same value.
   - **`Literal::from_text` widens too.** It accepts any text that the reader
     accepts where the type is expected, with widening, so
     `Literal::<kind::Int>::from_text("5")` is an `Int` that is written as
     `+5`. Otherwise the text of a literal that the codec widened, such as
     the `5` of a `Literal<kind::Int>`, would be refused when it was given
     back. It always widens, whatever the codec's setting, since it makes a
     value and does not read a document.
4. **Refusals are those of the other adoptions:** a refusal of `from` is an
   error of reading at the value, and a refusal of `to` is an error of writing,
   with the path of the value.
5. **A default is made by `from` from the literal of the basic type's
   default,** as the literal `0` for a `Nat`, and its refusal is reported
   where the argument is left out. A `TimeOfDay`'s default is the literal
   `00:00:00`; `Date`, `DateTime` and `OffsetDateTime` have no default, which
   the work on defaults may change.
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
- **The impls of the type that is replaced are kept,** such as those for `u64`
  when `Nat` is adopted. They are fixed text in the template, so leaving them
  out would make it conditional, and they are harmless: unused, and no warning,
  since Rust does not report an unused impl. Keeping them makes the rule above
  static: whether a basic type can be adopted as `u64` does not depend on what
  else the run adopts.
- **A name that is not a basic type is an error,** with a message that lists
  them. `Bool` and `Option` remain Rust's own, and are not basic types.

## Why `Literal` has a marker type

`Literal<K>` is one generic type, and `K` is one of eight marker types in
`literal::kind`, one for each basic type, as `kind::Nat` and `kind::Date`. A
marker has no values: it is an enum with no variants, used only as a type
argument. The marker's trait, `Kind`, gives what differs between the types:
the name, how the text is checked, and the narrow Rust type that `value()`
gives, which is a `u64` for `kind::Nat` and a `temporal::Date` for
`kind::Date`. So the code is written once, and the eight types are still
distinct.

- **Rust checks the type when the program is compiled.** A `to` that is
  declared to give a `Literal<kind::Float>` cannot give a
  `Literal<kind::String>`. This is what the spec already expects of the
  functions of an adoption, whose types Rust checks.
- **The markers are in a module of their own,** so that `kind::Date` and
  `kind::String` do not clash with `temporal::Date` or Rust's `String`.

The other options were these.

- **One `Literal`, without a marker,** whose type is checked when the program
  runs. A `to` that gave a literal of the wrong type would compile, and fail
  only when it wrote a value.
- **A struct for each basic type,** as `NatLiteral` and `FloatLiteral`. The
  types are as distinct, but the eight would each repeat the same methods.

## Marker types in Constructo itself

Constructo needs no marker types of its own. It has phantom type parameters
already
([decision 3](../../../decisions/0003-underscore-prefixed-type-parameters-may-be-unused/)),
as `enum Id<_Of> = Id(Nat)`, and the argument can be any type, such as
`Id<Order>`, so no empty type is needed to stand for one. But a phantom
distinguishes nothing in the data: `Id(5)` fits `Id<Order>` and
`Id<Customer>` alike, since the parameter leaves no trace in the value. The
generated Rust drops the parameter too
([decision 49](../../../decisions/0049-how-the-modules-and-names-in-rust-are-chosen.md)),
so both are the same `Id`.

The way to keep two kinds of identifier apart is two constructors, as
`enum OrderId = OrderId(Nat)` and `enum CustomerId = CustomerId(Nat)`. The tag
is in the data, so the checker finds a mix-up in the data itself, and the
difference survives into every language and into JSON. If a program is ever
found to want `Id<Order>` as a distinct Rust type, the place to change is
decision 49, which could keep the parameter as a `PhantomData` for a type of
one constructor, where it costs little.

## Open questions

- **The interaction with the work on defaults,** in particular whether the file
  of adoptions can give a default for a type that has none.
