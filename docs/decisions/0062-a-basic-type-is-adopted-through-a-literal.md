# 0062 - A basic type is adopted through a literal, 2026-12-07

## Issue

[Decision 55](0055-how-a-type-is-adopted-and-why-not-in-the-project-file.md) lets a program hold the values of a
constructor or an enum in a type of its own, but not those of a basic type: `Nat`, `Int`, `Float` and `String`, and
the date and time types `Date`, `TimeOfDay`, `DateTime` and `OffsetDateTime`. The case that matters most is the dates
and times. The runtime has its own types for them, which have no dependencies, and a program that uses chrono, time or
jiff wants its values in that library's types, without the runtime depending on any of those crates. The others matter
too: a `Float` as a decimal that keeps its digits, or a `Nat` as a `u32`.

Named functions are needed, rather than `From` impls, since Rust's orphan rule forbids a program to write
`impl From<temporal::Date> for jiff::civil::Date`, when both types are foreign to it.

The question was where the functions meet the codec. This is a **Fork**, worked out in the task
`docs/tasks/done/2026-12-03-date-time-literals/adopt-basic-types.md`, and recorded after the code, which the codegen
harness runs with the adoptions of `syntax/examples/codegen/basics/adopt.toml`.

## Factors

- A value of a basic type can hold more than the codec's Rust type: a `Nat` of any size, and a `Float` with its exact
  digits, as the scale of `1.50` that a decimal needs.
- A program must never read Constructo's syntax again, such as the escapes of a string or TOML's lower-case `t` in a
  date, since that would couple its code to the reader's in a way that nothing could check.
- Rust checks the types of the functions of an adoption when the program is compiled, and a function that gives a value
  of the wrong basic type should be found then, and not when a value is written.
- The adoptions of decision 55 are checked statically, against the run, and the rule for which Rust types already have
  the codec's impls should stay so.

## Options and Outcome

1. **The functions take and give the codec's Rust type,** as a `u64` for a `Nat` or a `temporal::Date`.
2. **The functions take and give a literal,** which holds the text and gives the value on request, with a marker type
   for the basic type.
3. As option 2, but **one literal type without a marker,** whose basic type is checked when the program runs.
4. As option 2, but **a struct for each basic type,** as `NatLiteral` and `FloatLiteral`.

Option 2 was chosen.

## Decision

**A basic type is adopted under `[rust.basic.X]`,** where `X` is the name of the basic type, with `type`, `from` and
`to`, as the other adoptions are. The adoption is for the whole run: every use of the basic type, in every project, is
the adopted type. A program that wants only some uses adopted names them in the declarations, as `enum Id = Id(Nat)`,
and adopts that constructor, which decision 55 already allows.

**The functions meet the codec at a `Literal<K>`,** of the runtime's module `literal`, where `K` is one of eight marker
types in `literal::kind`, as `kind::Date`. A marker is an enum with no variants, and its sealed trait gives what differs
between the basic types: how the text is checked, the Rust type of the value, the default and widening.

- `from` takes `&Literal<K>`, whose `text()` is the text as it was written, with the escapes of a string applied, and
  whose `value()` is the value in the codec's Rust type, or `None` where it does not fit.
- `to` returns `Literal<'static, K>`, made from a value with `new`, which cannot fail, or from text with `from_text`,
  which is checked by the reader's rules, with widening.
- A number or a string is written with its text, and a date or a time in its canonical form, since the value of a date
  or a time is the whole of it, and adopting it should not change how files are written.

**The rest follows the other adoptions,** and the earlier decisions on literals:

- Widening is the codec's: a `Nat` that is read where an `Int` is expected is a `Literal<kind::Int>`.
- A default is made by `from` from the literal of the basic type's default, and a `TimeOfDay`'s is midnight, the value
  with the most room to be advanced without crossing into the next day, as `0` is the least change for a `Nat`.
- A bare primitive, as `u32`, is written as `::std::primitive::u32`.
- A basic type cannot be adopted as a type that has the codec's impls already, and the impls of a basic type that is
  replaced are kept, unused, so that rule does not depend on what else is adopted.

## Pros and Cons of Options

### Option 1, the codec's Rust type

- Pros: the functions are the simplest, and need no new type in the runtime.
- Cons: it narrows every value to the codec's type before the program sees it, so a `Nat` too big for a `u64` cannot be
  read, and the digits of `1.50` are lost. `to` would write through the same narrow type, so a decimal or a big integer
  could not be written at all. An earlier draft chose this, and it was a mistake.

### Option 2, a literal with a marker

- Pros: the whole of the value is kept, and the program still gets the parsed value without reading the syntax. Rust
  checks that `to` gives a literal of the right basic type. The code is written once for the eight types. A literal
  that is read borrows its text, so reading copies nothing, and `value()` parses only when it is called.
- Cons: the functions name a type of the runtime and a marker, which is more to learn than a `u64`.

### Option 3, one literal without a marker

- Pros: one type, and no markers to learn.
- Cons: a `to` that gave a literal of the wrong basic type would compile, and fail only when it wrote a value.

### Option 4, a struct for each basic type

- Pros: the types are as distinct as with markers, and the names are plain.
- Cons: the eight structs would each repeat the same methods.

## Consequences

- A program can hold dates and times in the types of any library, a `Float` as an exact decimal, and a `Nat` of any
  size, and the runtime still has no dependencies.
- `Literal::from_text` always widens, whatever the codec's setting, since it makes a value and does not read a
  document, so the text of a literal that the codec widened, as the `5` of an `Int`, can be given back.
- The generated code keeps impls that are unused when a basic type is adopted. They cost nothing that a compiler does
  not remove, and Rust does not warn of an unused impl.
- `Date`, `DateTime` and `OffsetDateTime` have no default, adopted or not. Whether the file of adoptions can give a
  default for a type that has none is left to the work on defaults.
- It adds to the format of the file and to the runtime's API, and breaks nothing.
