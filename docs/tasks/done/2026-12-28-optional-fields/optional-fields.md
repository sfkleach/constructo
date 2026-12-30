# Task: Adding Optional Fields to Records

## Motivation

Currently:
- Records have mandatory named fields, where "optionality" is modelled with
  the `Option` type.
- Tuples have optional named fields which default to the default value of
  the type.

Part of the design of this feature was to only allow fields to be skipped in the
context of a constructor, so that we can correctly infer the default value. 

In this task we are going to allow record-variants of an enum to specify that
some fields are optional _and_ allow tuple-variants to an enum to specify
that some fields are mandatory. But this idea does not extend to bare records,
protecting the original design limitation/guarantee.

## Design

This is a breaking change. Every field and parameter of a constructor is mandatory unless it is marked as optional, and
the mark is the same for records and tuples:

```
enum Server = Server { host: String, port?: Nat };
enum Image = Image(String, width?: Nat, alt: String);
```

- **The marker is `?:`, in place of the `:`.** It is one token, so `port ?: Nat` is allowed and `port? : Nat` is an
  error of the syntax.
- **Only a named field or parameter can be optional.** An unnamed parameter is always mandatory, as it is now.
- **Anything unmarked must be supplied,** so leaving out `alt` is an error. This is what breaks: a named parameter of a
  tuple can always be left out now.
- **Optional and mandatory ones can be in any order.** Unnamed parameters still come before named ones.
- **What is left out takes the default of its type,** as in [decision
  18](../../../decisions/0018-an-omitted-named-argument-takes-the-default-of-its-type.md). There are no declared
  defaults.
- **The defaults of the types do not change.** Whether a part is mandatory only decides whether a use of the constructor
  has to supply it. A default value is made by supplying every part, mandatory or optional, with its own default, so
  that of `Server` is `Server { host: "", port: 0 }`.
- **Arguments are bound as they are now.** Positional arguments bind a prefix of the parameters, named or not, and the
  rest are given by name.
- **A bare record has no optional fields,** even inside a constructor, as in `At(pos: { x: Nat })`. It names no
  constructor that says what the missing field would be.

`port?: Nat` and `port: Nat?` are different. The first may be left out, and is then `0`. The second must be supplied,
even if only as `None`. `port?: Nat?` may be left out, and is then `None`.

### An optional part needs a usable default

`when?: Date` is an error at the declaration, since a `Date` has no default and so leaving out `when` would always fail.
The message suggests an `Option`, which always has the default `None`. It is written `Option<Date>` and not `Date?`, as
types are in every message:

```
enum Event = Event(title: String, when?: Date);

ERROR: Argument when cannot be optional, as type Date has no default value; use Option<Date> (ev.types, line 1, col 35)
```

Under `--no-prelude` there may be no `Option`, so the message has no suggestion.

The check is to build the default of each optional part and validate it, when the types file is read. That finds each of
the ways in which a default can fail:

- the type has none, as `Date`, `DateTime`, `OffsetDateTime` and `Regex`;
- the type is a type parameter, as in `x?: T`, or its default needs one, as that of `Box<T>` does for
  `enum Box<T> = Box(content: T);`;
- the default would contain itself, as that of an enum whose first constructor leads back to it;
- the default fails a `where` clause, as `Span(lo: 0, hi: 0)` fails the clause of
  `enum Span = Span(lo: Nat, hi: Nat) where lo < hi;`.

The consts are already validated when their types file is read, so this is no new kind of work at that point.

A default is therefore fixed by the declaration, and never depends on where the constructor is used. A type parameter
has no default, so `x?: T` is an error, though `x?: [T]` and `x?: Option<T>` are fine, as their defaults are `[]` and
`None` whatever `T` is. Now, the default of an omitted `x: T` is that of whatever `T` turns out to be, which has to be
worked out from the surroundings, and `check` and a typed query do not always agree about it.

One case still waits until the part is left out: a default that is over `--default-limit`, since that is a setting of
the run and should not decide whether a declaration is valid.

### A left-out field behaves as a left-out argument does

Every part of the system already has a rule for an argument that is left out of a tuple. A field that is left out of a
record with a constructor follows the same rule:

| Where                          | A field that is left out                                                           |
|--------------------------------|------------------------------------------------------------------------------------|
| A typed query                  | is its default, and is written if `update` changes it.                             |
| An untyped query               | is an error to read, which says to supply the types.                               |
| `convert --to=json-typed`      | is written as its default.                                                         |
| `convert --from=json-typed`    | may be missing from the JSON if it is optional, and is then left out of the value. |
| `json-exact` and `xml`         | is not written, since the value is written as it stands.                           |
| Generated code, when it reads  | is filled in with its default, so the Rust types do not change.                    |
| Generated code, when it writes | is written, as every field is, even if it is equal to its default.                 |

An untyped query now says `This record has no field port`. For a record with a constructor that is no longer known to be
so, and the message becomes like the one for an argument: `This Server does not give port, and without the types it
cannot be known whether it is left to its default; supply the types`. A bare record keeps the present message.

### No migration

Nobody is known to use the package yet, so it is safe to break: there is no migration path, no tool and no period in
which both rules work. The types files, values files and lessons in this repository are updated as part of the task.

## Reasons

- **A forgotten argument is reported.** Now, `Rect(w: 2.0)` has a height of `0.0` without a word. Decision 18 noted that
  there was no way to forbid that.
- **One rule for records and tuples.** The alternative was to keep the two opposite defaults, with a marker for optional
  in records and another for mandatory in tuples. That breaks nothing, but needs two markers, and a declaration could
  not be read without knowing which kind it is.
- **Named parameters can still be given by position, to avoid stutter.** `Something(Foo(...))` is better than
  `Something(foo: Foo(...))`, where the name repeats what the constructor already says. [Decision
  17](../../../decisions/0017-tuple-constructors-may-have-named-parameters.md) has the rule but not this reason, so the
  decision record for this task should give it. It is also what tells a tuple from a record: a record is for values in
  which every part should carry its label.
- **A marker on each part, and not a `|` between a mandatory half and an optional half.** Since arguments can be given
  by position, their order matters, and moving a parameter across a `|` can change what a file means. If `lo` becomes
  optional in `Range(lo: Nat, hi: Nat)`, the declaration would be `Range(hi: Nat | lo: Nat)`, and an existing
  `Range(1, 10)` would still be accepted with its two numbers swapped. A `|` would also keep an optional parameter from
  coming first, where it has to be to avoid the stutter.
- **No optional unnamed parameters.** `Image(String, width?: Nat)` already allows both `Image("a.png", 640)` and
  `Image("a.png", width: 640)`, so leaving out the name would add nothing, and nothing would then say what was omitted.
