# Type checking

A values file holds data-values, and a types file can hold consts, whose values are data-values as well. The type check
decides whether such a value fits the types that were declared. This document gives the rules, the messages and the
options. It comes after the checks of [the validity of the declarations](validity-checks.md), and it is stage 5 of a run
of [the check command](check-command.md). It is skipped by `--no-type-check`, and then a value only has to parse.

## What is in scope

A value sees every enum and every const of every types file of the run, and of the prelude. That is because the types
files must come before the values files, and the order of declarations does not matter. A name is resolved in the
project of the file that writes it, as [resolving identifiers](resolving-identifiers.md) says.

A values file holds top-level values separated by semi-colons. Each is checked by itself, and nothing is carried from
one to the next. So the type that a generic parameter takes in one value has no effect on the next.

## What a value can be

| Value                | Example                                 | Fits                                            |
|----------------------|-----------------------------------------|-------------------------------------------------|
| Natural number       | `5`                                     | `Nat`, and with widening `Int` and `Float`      |
| Integer              | `+5`, `-5`                              | `Int`, and with widening `Float`                |
| Float                | `5.0`                                   | `Float`                                         |
| String               | `"text"`                                | `String`                                        |
| Date                 | `Date@"2026-12-03"`                     | `Date`                                          |
| Time of day          | `TimeOfDay@"14:30:00"`                  | `TimeOfDay`                                     |
| Local date-time      | `DateTime@"2026-12-03T14:30:00"`        | `DateTime`                                      |
| Offset date-time     | `OffsetDateTime@"2026-12-03T14:30:00Z"` | `OffsetDateTime`                                |
| Regex                | `Regex@r"[0-9]+"`, `⫽[0-9]+⫽`           | `Regex`                                         |
| Array                | `[1, 2]`                                | `[T]` when every element fits `T`               |
| Untagged record      | `{ x: 1, y: 2 }`                        | a record type with those fields                 |
| Tagged value         | `Circle { radius: 1.0 }`                | the enum that declares the constructor `Circle` |
| Reference to a const | `limit`, `null`                         | the type of the const                           |

The sign decides the type of a number. `+5` is an `Int`, even though it is not negative, so it does not fit a `Nat`:
the error is `Expected Nat but found Int`. A negative number never fits a `Nat`. A number with a point is a `Float`,
and the fraction may be followed by an exponent, as in `1.5e3`. `1e5` is not a number.

### What a number is

The text of a number decides its type, and the values of each type are these, as decision 45 says:

- A `Nat` is a whole number that is zero or more, and an `Int` is a whole number, of any size.
- A `Float` is a real number, or one of the three values that are not finite: +∞, −∞ and nullity, with Anderson's
  transreal arithmetic as their theory. Nullity is equal to itself.
- The notation writes only the rationals among the reals. A `Float` is written as an integer over a power of ten, and
  its value is that number exactly, so `1.50` and `1.5` are the same value, and `0.1` is one tenth.
- There is no distinct negative zero value. `-0.0` and `-0` are correct texts, if a little odd, and are the same
  values as `0.0` and `+0`.
- The values that are not finite have no text yet, so no value in a file is one of them.

A program that holds a `Float` in a binary type, such as an `f64`, holds the nearest value that the type has. That is
an approximation made by the program, and it is not what a `Float` is.

### Numbers and widening

By default a number fits any type that is at least as wide as its own, where `Nat` is narrower than `Int`, which is
narrower than `Float`. So `5` can be given for a `Float`. `--no-widening` makes each number exact: `5` is only a `Nat`.
Widening applies in the same way to a reference to a const, as below, and to the elements of an array. A program that
holds a `Float` in a binary type may lose precision for a very large `Nat` or `Int` that is widened to it.

### Strings

A string is written between two `"`, and a backslash in it starts an escape. It may also be written raw, as in Rust, in
which a backslash is kept as it is written and nothing is an escape:

```
"C:\\temp\\new"
r"C:\temp\new"
r#"She said "no"."#
```

A raw string is an `r`, any number of `#`, a `"`, the text, and then a `"` followed by the same number of `#`. So with
enough `#` the text can hold a `"`. The `r` must not touch a name or a number before it, and the `#` or `"` follows it
at once. As any string does, a raw one ends on the line where it starts and holds no control characters, a tab included.

A raw string is only another spelling: it gives the same value as the ordinary string with that text. It can be written
wherever a string can, in values and types files, in queries and `where` clauses, and in the literal of a basic type,
as in `Date@r"2026-12-03"`. `convert` does not keep the spelling: a `String` comes out with escapes where it needs them.

### Dates and times

`Date`, `TimeOfDay`, `DateTime` and `OffsetDateTime` are basic types, as `Nat` is, and a literal fits only its own
type: there is no widening between them, so a `Date` is not a `DateTime` at midnight, and a `DateTime` is not an
`OffsetDateTime`. The error is `Expected Date for argument d but found TimeOfDay`. Their text has been checked already,
since a literal that is not a valid date or time is an error of the syntax. See
[decision 63](../decisions/0063-there-are-four-date-and-time-types.md).

### Regexes

`Regex` is a basic type, whose values are patterns in I-Regexp,
[RFC 9485](https://www.rfc-editor.org/rfc/rfc9485.txt), and only a `Regex` fits it: a `String` does not. A regex is
written as `Regex@`, followed at once by a string, raw or not, or between two `⫽` (U+2AFD). The second form is raw, on
one line, has no control characters and cannot hold a `⫽`. Both give the same value.

The pattern is checked when it is read, so a mistake in it is an error of the syntax, as `Invalid Regex: This '(' is not
closed`, whether or not the types are checked. So is a pattern that compiles to more than 10 MiB, which a large count
on a repetition can do, as `((a{1000}){1000}){1000}`, and one with groups nested more than 50 deep.

I-Regexp is smaller than the dialects of most tools. It has no anchors, back-references, look-around, flags, lazy
repetitions or `\d`, `\w` and `\s`; `[0-9]` and `\p{Nd}` do the work of `\d`. `^` and `$` are ordinary characters.
See [decision 68](../decisions/0068-regex-is-a-basic-type-and-its-dialect-is-i-regexp.md).

### Tagged values

A constructor belongs to one enum, which decides the type of the value. The form that is written has to be the form that
was declared, for each of the four forms of a variant:

| Declared as           | Written as               | Wrong form                          |
|-----------------------|--------------------------|-------------------------------------|
| `Dot`                 | `Dot`                    | `Constructor Dot takes no fields`   |
| `Circle { r: Float }` | `Circle { r: 1.0 }`      | `Constructor Circle takes a record` |
| `Pair(Nat, Nat)`      | `Pair(1, 2)`             | `Constructor Pair takes a tuple`    |
| `Items[Nat]`          | `Items[1, 2]`            | `Constructor Items takes an array`  |

So `Ping()` is a tuple with no values and `Pong {}` is a record with no fields, and neither is accepted for the other or
for a bare `Ping`. The array form is a form of its own, and `Items([1, 2])` is not accepted for it, nor `Items[1, 2]`
for a tuple that takes an array.

**Records.** The fields of the value must be those of the declaration, as a set, in any order, except that one that is
[marked as optional](#optional-parts) may be left out. `Duplicate field X`,
`Unknown field X in NAME` and `Missing field X in NAME` are the errors, where NAME is the constructor, or `record` for
the fields of an untagged record. The position of a missing field is that of the record.

**Tuples.** The arguments are bound to the parameters:

- The arguments come first by position, and then by name as `name: value`. Positional arguments bind a prefix of the
  parameters, and the named ones may then follow in any order.
- An argument can only be given once, whether by position or by name: `Argument x is given more than once in NAME`. A
  name that is not a parameter is `Unknown argument z in NAME`.
- A parameter that is [marked as optional](#optional-parts) may be left out. Any other must be supplied, or else
  `Missing argument x in NAME` is reported, or `Constructor NAME takes N value(s) but has M` if it has no name.
- The names of the parameters are not part of the type. They only decide which parameter an argument is for.

**Arrays.** Every element must fit the one element type of the declaration. The elements are plain values, with no
names.

### Optional parts

A field or a parameter of a constructor is mandatory unless it is marked as optional, with `?:` in place of its `:`:

```
enum Server = Server { host: String, port?: Nat };
enum Image = Image(String, width?: Nat, alt: String);
```

So `Server { host: "a" }` and `Image("a.png", alt: "A")` are accepted, and `Image("a.png", 640)` is `Missing argument
alt in Image`. Only a part with a name can be optional, and a record without a constructor has no optional fields. The
two kinds can be in any order. See
[decision 72](../decisions/0072-a-part-of-a-constructor-is-mandatory-unless-it-is-marked-optional.md).

`port?: Nat` is not `port: Nat?`. The first may be left out, and is then `0`. The second must be given, even if only as
`None`.

An optional part that is left out takes the default value of its type. The default depends on the type alone, and is
made with every part of a constructor, mandatory or optional:

| Type                                 | Default                                                              |
|--------------------------------------|----------------------------------------------------------------------|
| `Nat`, `Int`                         | `0`                                                                  |
| `Float`                              | `0.0`                                                                |
| `String`                             | `""`                                                                 |
| `TimeOfDay`                          | `TimeOfDay@"00:00:00"`, midnight                                     |
| `Date`, `DateTime`, `OffsetDateTime` | none, as below                                                       |
| `Regex`                              | none                                                                 |
| an array                             | `[]`                                                                 |
| a record                             | the record of the defaults of its fields                             |
| an enum                              | its first constructor, with the defaults of its fields or parameters |

So the order of the constructors of an enum matters: the prelude has `enum Bool = False, True;` so that the default of a
`Bool` is `false`, and `Option<T>` has `None` first. The checker only checks, and does not write the omitted values out.

A default is fixed by the declaration, so a part whose default cannot be used is an error where it is declared as
optional, whether or not anything leaves it out:

- `Argument when cannot be optional, as type Date has no default value; use Option<Date>`, if the type is a `Date`, a
  `DateTime`, an `OffsetDateTime`, a `Regex` or a type parameter, or its default contains one of these or contains the
  type itself. See [decision 66](../decisions/0066-the-defaults-of-the-date-and-time-types.md).
- `Argument during cannot be optional, as the default of Span fails its where clause: lo < hi, with lo = 0, hi = 0; use
  Option<Span>`, if a constructor in the default has a [`where`](#where-clauses) that the default does not pass.
- `Argument x cannot be optional, as the default value of T is nested more than N levels deep; use Option<T>`, if it is
  nested too deeply.

A check of a declaration has three results: it is correct, it is not, or the checker cannot tell. A `where` clause has
to be tried on the default of its own constructor, which cannot be built if it has more nodes than `--default-limit` or
is nested more than 200 levels deep. That is an error too, since `check` does not pass what it has not established:
`Cannot tell whether argument x can be optional, as the default of T has more than N nodes, so its where clause was not
tried; raise --default-limit or use Option<T>`. So the limit decides whether there is an answer, and never what the
answer is. The size of a default with no such clause does not matter to its declaration.

A message starts with `Field` for a field. The default of an `Option` is always `None`, which is why it is suggested,
except under `--no-prelude`. A type that is never defaulted is not affected. The type parameters of the enum are left
open, so `x?: T` is an error, but `x?: [T]` and `x?: Option<T>` are not, as their defaults do not depend on `T`.

The size of a default is checked where the part is left out, since the limit is a setting of the run:
`The default value of T has more than N nodes, which is too large; give argument x or raise --default-limit`,
or `give field x` for a field.

The size of a default is the number of values in it, counted without building it. The limit is applied to each part that
is left out, and `--default-limit=N` sets it, with 10,000 as the default. An enum whose first constructor contains the
enum has no default, so write the base case first, as in `enum List<T> = Nil, Cons { head: T, tail: List<T> };`.

## Generic types

The type parameters of an enum are replaced with fresh unknown types each time a constructor is used. The unknowns
are then fixed by the values that are met, across the whole of the top-level value. So

- `Cons { head: 1, tail: Cons { head: "a", tail: Nil } }` is an error, `Expected Nat but found String`, at the `"a"`;
- `Cons { head: null, tail: Nil }` is fine, and so is `[None, Some(1)]`.

Where two numbers meet in an unknown type the result is the wider type, so `[1, 2.5]` has type `[Float]` and
`[1, +2]` has type `[Int]`. This is the join, and it needs widening: under `--no-widening` these are errors. A type
that was fixed by a declaration is not joined. An element of an `[Nat]` cannot be `2.5`.

An untagged value at the top level, such as `{ x: 1 }` or `[1, 2]`, names no type, so nothing says what it should be.
It is only checked for being consistent in itself, and what is inside it is checked as it would be anywhere else. So
`{ x: 1 }` and `[1, 2]` pass, and these fail:

- `{ a: 1, a: 2 }`, with `Duplicate field a`;
- `[1, "x"]` and `{ a: [1, "x"] }`, with `Expected Nat but found String`;
- `{ a: Missing }`, with `Unknown constructor Missing`.

## Optional values

`Option<T>` is declared in the prelude as `enum Option<T> = None, Some(T);` and `T?` in a type is written for it by
the parser. So `retries: Nat?` is a field of type `Option<Nat>`. A value of type `Nat` is not accepted where an
`Option<Nat>` is expected, whatever the syntax, because the structure of a value must not depend on the types: it has
to be `Some(3)` or `3?`. The postfix `?` on a value is experimental and has to be switched on with `-x=some-query`.
Without it the error is `Postfix '?' is experimental; enable it with --experimental=some-query`. The [configuration
file](config-file.md) can switch it on too.

Under `--no-prelude` there is no `Option` unless the user declares one, and `T?` is then an unknown type.

## Consts

A const is a name for a value, and does not take fields. Its name starts with a lowercase letter or an underscore, which
is what tells it from a constructor wherever it is written.

```
const limit: Nat = 5;
const none<T>: Option<T> = None;
const names = ["a", "b"];
```

### The type of a const

The type is the one that is written, or if it is left out, the type that is worked out for the value, as for a top-level
value. So `0` is a `Nat`, `+0` an `Int`, `0.0` a `Float`, `Date@"2026-12-03"` a `Date`, a tagged value has the type
of its enum, and `[1, 2.5]` is `[Float]`. A type that is inferred is never wider than the value: a user who wants
`const x` to be an `Int` has to write the type.

The parts that the value leaves open are generalised: `const e = [];` has the type `[T]` for any `T`, and
`const m = null;` is an `Option<T>`. Each reference instantiates them again, so two uses of `null` in a value may have
different types. A const that is written with a type may have type parameters, which are in scope in that type only,
and which follow the rules of the parameters of an enum. A const without a type may not have them: `Type parameters of
const NAME need a type`.

The value of a const is checked against its type, with the same rules as a value in a values file. The value of a
generic const is checked with its parameters as unknown types, so it is good whatever type is chosen.

If the inferred type has more than 10,000 nodes the const is refused: `The type of const NAME has more than N nodes,
which is too large to infer; give it a type or raise --infer-limit`. The limit is `--infer-limit=N`. It is there because
a short value can have a type that is exponentially large when it is written out. It applies to consts: validating a
value against a `where` allows its type at least the 10,000 nodes of the default, however low the limit is set.

The types are worked out in the order of the references between the consts, so a const may refer to one that comes
later. A const whose type cannot be worked out is reported once, and the consts that refer to it are not checked against
it, so one mistake is not reported again for each of them.

### References

A value may always refer to a const of a types file. The definition of a const may refer to another const only under
`--allow-refs`, and then the references must not form a circle. See [validity checks](validity-checks.md). The consts of
the prelude, `null`, `true` and `false`, can always be used.

The type of a reference is the type of the const, and it is accepted wherever a value of that type would be, with the
same widening. So `const x: Nat = 0;` can be used where an `Int` is expected, but not under `--no-widening`, and a
`Nat` const is not accepted for an `Option<Nat>`. The mismatch says `Expected Int but found const x of type Nat`.

A bare name in a value is a constructor if it starts with a capital letter, and a const if it starts with a lowercase
letter or an underscore. The form of the name says which, without a lookup, so a values file can be read without the
types. `Unknown constructor X` is reported for a capital name that is not a constructor, and `Unknown const x` for the
other. A const takes no fields, so `x { a: 1 }` is a syntax error and not a type error.

### Record types

An untagged record has a type that is written as `{ left: String, right: String }`. It is closed: a value fits it only
if it has exactly those fields, in any order. Two such types are the same type if they have the same fields with the
same types, whatever the order. A tagged record never has an untagged record type, and an untagged record is never a
value of an enum, so `const x: { a: Nat } = Foo { a: 1 };` and `const x: Foo = { a: 1 };` are both errors. `{}` is the
record with no fields. There is no type of records with at least some fields.

## Where clauses

A constructor may be followed by `where` and an expression, which its values must satisfy:

```
enum Span = Span(lo: Nat, hi: Nat) where lo < hi;
```

The expression is one of [the query language](query-command.md#the-language) without `#values` and without an
assignment. It ends where such an expression ends, so it may hold commas of its own, as the arms of a `match` do. A bare
constructor, and one with an empty body, has nothing to constrain: `Constructor Point has no fields or parameters for a
where to constrain`. There is no `where` for a whole enum, a record type or an array type. `where` is not reserved.

### What a clause sees

- The fields and the named parameters of its constructor, by their bare names. One hides a const of the same name.
- `self`, the whole value, and in a tuple constructor `self.0`, `self.1` and so on. `self` is of this constructor and no
  other of its enum, so `self.y` is an error if this constructor has no `y`.
- The consts and constructors of the types, named as the file that writes the clause names them.

It sees nothing outside the value that it constrains.

### Checking the clause

Each clause is checked when its types file is read, as a typed query is checked, and it must be a `Bool`. A part of it
to which the types cannot give one type is accepted, and is judged as it is evaluated, but the whole must be known to be
a `Bool`. Nothing is known of a type parameter, so a clause on `Range<T>` may use `==` on two values of `T` and not `<`.
The error has the note `in the where of C`. These checks come after those of the consts, and are skipped by
`--no-type-check`.

### Validating values

A value that has passed the type check is validated from the inside out: the clause of a constructor is evaluated once
the values inside it have passed, so it can rely on them. Parts that are left out have their defaults, consts their
values and numbers the types of their places. `--no-type-check` skips validation.

A clause is split at the `and` and `&&` that are at its top, and the parts are evaluated in order. The first that is
false is reported at the value, with its text, the values that it was given, and where it is:

```text
ERROR: Account fails its where clause: password.char_count() >= 12, with password.char_count() = 9 (quiz.values, line 12, col 5); the where is at account.types, line 6, col 9
```

A comparison shows its operands that are not written out, and `=~` its left one only. Any other part shows the fields
that it names. A long value is cut short. An `or`, a `not(...)`, an `if` or a `match` is reported whole. An error while
a part is evaluated, such as a division by zero, fails it: `C fails its where clause: PART, which cannot be evaluated:
REASON`. One failure is reported for each top-level value.

The values that a message shows are those of the data, so a clause such as `password =~ substring ⫽[0-9]⫽` shows a
password that fails it.

### Defaults and consts

The default of an optional part is validated where the part is declared, as [above](#optional-parts), and it is an
error if that cannot be done. A type that is
never defaulted is not affected, so `Span(lo: Nat, hi: Nat) where lo < hi` is legal although `Span(0, 0)` fails it, and
`during?: Span` is an error. The clause of a constructor sees the defaults of the parts that a value leaves out, so if
`lo` and `hi` are optional in `Span`, the value `Span()` fails.

Every const is validated when its types file is read, whether or not it is used, with the note `in the const x`. A const
is validated after those that it needs, and one that needs itself is an error: `The const origin cannot be validated,
since that needs its own value, through the where of P`.

### Cost

The time that a clause takes is not limited, so `(0..n).iter()` with `n` from the data can run for a very long time. A
`walk_match` has the limit of one in a query, with the factor 2, which `--walk-factor` does not change. A clause has no
limit of memory of its own, and while a nested value is validated a copy of each part that encloses it is held.

## Errors

Every type error says what was expected and what was found:

```text
ERROR: Expected Nat but found String (bad.values, line 1, col 27)
```

- The position is that of the innermost term that is wrong, which is a literal or a constructor. Only that term is
  reported, so one mistake does not cause a series of messages about the terms around it.
- What is expected is a type as it is written, with `Option<Nat>` for `Nat?`, and `_` for a type that is still
  unknown. What is found is `Nat`, `Int`, `Float`, `String`, `Date`, `TimeOfDay`, `DateTime`, `OffsetDateTime`, `Regex`,
  `an array`, `a record`, `NAME of type ENUM` for a constructor, or `const NAME of type TYPE` for a const.
- An argument of a constructor that has named parameters says which: `Expected Nat for argument width but found String`.
  This is not said for an argument that ends in `?`, which has the same position as its `Some`.
- An error that would make a type contain itself says `Cannot use X, which would make a type that contains itself`.

One error is reported for each top-level value, and for each const. The first one ends the run, so that is the only
error, unless `--continue` is given, in which case the check goes on with the next value, including the values of
later files. The consts are checked before the values. A types file with an error in a const is `FAILED` in the
verbose output even if its error was not one of those reported, and a values file that was not reached is not listed.

## Related

- [The check command](check-command.md), for the stages around this one.
- [Validity checks](validity-checks.md), which must pass first.
- [Resolving identifiers](resolving-identifiers.md), for the scope of names.
- [The codegen command](codegen-command.md#numbers), for the range of a number in Rust, and the one change that a
  mapping may make, to the precision of a `Float`.
- Decisions 9 to 11, 13 to 20, 22, 45 and 69, in `docs/decisions/`.
