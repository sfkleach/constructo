# Task: Work out the type arguments of the constructors in a query

## Objective

Have a typed query refuse a generic constructor whose parts disagree about a type parameter, as `check` does. With
`enum Pair<T> = Pair(T, other: T);`, this query should be an error before it runs:

```
#values.map(|v| Pair(1, "a"))
```

Now it writes `Pair(1, "a");`, which `check` refuses with `Expected Nat for argument other but found String`.

## Background

A typed query checks that a constructor has the form, the parts and the types that it is declared with, which was fixed
on the branch `fix/query_type_checking`. Each part is compared with its declared type, but on its own. A type parameter
counts as a type that is not known, so anything fits it, and nothing compares its two uses.

Nor is what the parts say about `T` kept. A constructor that a query builds has the type `Pair<_>`, whose argument is
not known, so whatever is done with the value is checked less than it could be. With
`enum List<T> = Nil, Cons { head: T, tail: List<T> };`:

| In the query                                                | Now                                       |
|-------------------------------------------------------------|-------------------------------------------|
| `Pair(1, "a")`                                              | Is written.                               |
| `Cons { head: "a", tail: v.numbers }`                       | Is written.                               |
| `Cons { head: 1, tail: Cons { head: "a", tail: Nil } }`     | Is written.                               |
| `Cons { head: "a", ..Cons { head: 1, tail: v.numbers } }`   | Is written.                               |
| `[Some(1), Some("a")]`                                      | Is written.                               |
| `Some(1) == Some("a")`                                      | Is an error only when a value arrives.    |
| `enum E = E(n: Nat) where Pair(n, "a") == Pair(n, "a");`    | Is accepted by `check`.                   |

## Where the work is

- In [typed_check.rs](../../../src/query/typed_check.rs), `built` checks the parts of a constructor, and the `Ctor`
  case of `expr_unrecorded` then gives it the type `ctor_type(name, None)`, in which every type argument is unknown.
  The arguments have to be worked out from the parts, by matching the declared type of each with the type that was
  found, and put in that type.
- In [eval.rs](../../../constructo-runtime/src/query/eval.rs), a constructor that is built has no type at all. Where
  a part is only known once a value arrives, as in `Pair(1, v.name)` without `--type`, the same matching is needed
  there.

## Points to watch

- **Numbers join, as in `check`.** `Pair(1, 2.5)` is a `Pair<Float>` and stays legal. `merge` in `typed_check.rs` and
  `join` in the runtime already do this for the elements of an array.
- **A parameter that no part fixes stays unknown,** as the `T` of `None` does. `Pair(None, Some(1))` is a
  `Pair<Option<Nat>>`, and one unknown must not hide what another part says.
- **A `..base`** fixes the type parameters too, for the fields that it supplies. A field that is replaced should not
  count: `Box { of: "a", ..b }`, where `b` is a `Box<Nat>` and `of` is the only use of `T`, is a legal `Box<String>`.
- **More queries are refused.** Values that now have an unknown type will have a known one, so the later checks on them
  apply. That is the aim, but it needs tests that legal queries still pass, and a changelog entry.
- **It stays fast.** A constructor nested in others must not be matched again at each level, since that could double the
  work each time.
- **An omitted argument needs nothing here,** now that
  [optional fields](../done/2026-12-28-optional-fields/optional-fields.md) are done. An optional part has a default
  that does not depend on a type parameter, and leaving out a mandatory one, as in `Tagged("a")` for
  `enum Tagged<T> = Tagged(name: String, value: T);`, is an error whatever `T` is.

## Decided

A constructor is checked both before the query runs and as it is built. What the types show is refused before the
query runs. Without `--type`, a query such as `Pair(1, v.name)` can only be decided once a value arrives, and to pass
it unchecked would be to take "cannot tell" for "correct".

The work is laid out in [the plan](plan.md).

## Documentation

The [query spec](../../specs/query-command.md) says that this is not checked, with `Pair(1, "a")` as its example.
That sentence goes when the task is done.
