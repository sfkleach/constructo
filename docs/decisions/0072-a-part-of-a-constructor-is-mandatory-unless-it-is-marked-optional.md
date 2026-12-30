# 0072 - A part of a constructor is mandatory unless it is marked optional, 2026-12-30

> Amends [decision 17](0017-tuple-constructors-may-have-named-parameters.md) and
> [decision 18](0018-an-omitted-named-argument-takes-the-default-of-its-type.md), under which every named parameter of
> a tuple could be left out and no field of a record could,
> [decision 56](0056-a-generated-class-may-give-a-named-parameter-its-default.md), on which parts of a generated class
> have a default, and [decision 66](0066-the-defaults-of-the-date-and-time-types.md), on where a missing default is an
> error.

## Issue

A field of a record always had to be given, and a named parameter of a tuple never did. So a record could not leave a
field to its default, and a tuple could not insist on an argument: `Rect(w: 2.0)` had a height of `0.0` without a word.
Decision 18 noted that there was no way to forbid that. This is a **Fork** over how a declaration says which parts can
be left out.

## Factors

- An argument that is forgotten should be reported.
- One rule for records and tuples is easier to read than two opposite ones.
- Arguments can be given by position, so the order of the parameters is part of what a file means.
- A default should mean the same wherever the constructor is used.
- Nobody is known to use the package yet, so a breaking change is cheap now and will not be later.

## Decision

**Every field and parameter of a constructor is mandatory unless it is marked with `?:` in place of its `:`,** and the
marker is the same for records and tuples:

```
enum Server = Server { host: String, port?: Nat };
enum Image = Image(String, width?: Nat, alt: String);
```

- **The marker is one token,** so `port ?: Nat` is allowed and `port? : Nat` is an error of the syntax.
- **Only a named part can be optional.** `Image(String, width?: Nat)` already allows both `Image("a.png", 640)` and
  `Image("a.png", width: 640)`, so an optional part without a name would add nothing.
- **Optional and mandatory parts can be in any order,** after the unnamed ones.
- **What is left out takes the default of its type,** as in decision 18. There are still no declared defaults, and the
  defaults of the types do not change: that of `Server` is `Server { host: "", port: 0 }`, though `host` is mandatory.
- **A bare record has no optional fields,** even inside a constructor, as in `At(pos: { x: Nat })`. It names no
  constructor that says what a missing field would be.
- **A default is fixed by the declaration.** An optional part whose type has no usable default, whatever the reason, is
  an error where it is declared, and the message suggests an `Option`. So `when?: Date` is an error, and so is `x?: T`,
  as a type parameter has no default, though `x?: [T]` and `x?: Option<T>` are not. The size of a default waits until
  a part is left out, since a setting of the run should not decide whether a declaration is valid.
- **A check has three results: correct, incorrect, or that it cannot tell.** A `where` clause cannot be tried on a
  default that is too large or too deep to be built. `check` promises that what it passes is correct, so not being able
  to tell is an error, with a message that says so. A limit may decide whether there is an answer, but never what the
  answer is. Each type in a default is tried on its own, so that this is rare.
- **A named parameter can still be given by position, to avoid stutter.** `Something(Foo(...))` is better than
  `Something(foo: Foo(...))`, where the name repeats what the constructor already says. Decision 17 has the rule without
  this reason. It is also what tells a tuple from a record, which is for values in which every part should carry its
  label.
- **A field that is left out behaves as an argument that is left out does,** in `query`, `convert` and generated code.

## Consequences

- A schema whose values leave out named arguments has to mark those parameters, and there is no migration tool.
- `port?: Nat` and `port: Nat?` are different. The first can be left out, and is then `0`. The second has to be given,
  even if only as `None`.
- Making a mandatory part optional does not break any value. Making an optional one mandatory does.
- An untyped query cannot tell a field that was left out from one that does not exist, so its message says to supply
  the types.
- In a generated class, only an optional part has a default, whether it is a field or a parameter.
- The API of `constructo-runtime` changes, so code that was generated before has to be generated again.

## Options and Outcome

1. A marker on each optional part, with one rule for records and tuples. **Chosen.**
2. Keep the two opposite rules, with a marker for optional in records and another for mandatory in tuples.
3. Separate the mandatory parts from the optional ones with a `|`.

## Pros and Cons of Options

### Option 1: a marker on each part

- Pros: one rule, a part says for itself what it is, and any order is possible.
- Cons: it breaks every schema that relied on leaving out a named argument.

### Option 2: two opposite rules

- Pros: nothing breaks.
- Cons: there are two markers, and a declaration cannot be read without knowing which kind it is.

### Option 3: a separator

- Pros: one symbol for a whole declaration.
- Cons: moving a parameter across the `|` can change what a file means. If `lo` becomes optional in
  `Range(lo: Nat, hi: Nat)`, the declaration would be `Range(hi: Nat | lo: Nat)`, and an existing `Range(1, 10)` would
  still be accepted, with its two numbers swapped. An optional parameter could also not come first, where it has to be
  to avoid stutter.

## Additional Notes

Before this decision, the default of an omitted `x: T` was that of whatever `T` turned out to be, which had to be worked
out from the surroundings. `check` and a typed `query` did not always agree about it. That case can no longer arise.
