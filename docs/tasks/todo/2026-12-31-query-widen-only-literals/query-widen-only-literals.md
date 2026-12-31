# Task: Widen only literals in queries

## Overview

By [decision 73](../../../decisions/0073-a-literal-widens-only-where-its-place-asks-for-it.md), a number in a query
widens only if it is a literal, and only where its place is declared to hold a given wider type. Several places do not
follow this yet, and accept queries that hide a type error. This task is to change them. It is a breaking change.

## What to change

Here `n` is a `Nat`, `f` is a `Float`, and `Q` is declared as `Q(Float)`.

| Query                                      | Now      | By the rule | Why                                       |
|--------------------------------------------|----------|-------------|-------------------------------------------|
| `[1, v.f]`, `[1, 2.5]`                     | Accepted | Error       | The elements are of one type `T`          |
| `[Some(v.n), Some(v.f)]`, `[[1], [v.f]]`   | Accepted | Error       | As above                                  |
| `Pair(v.n, v.f)`, `Pair(1, v.f)`           | Accepted | Error       | Both parts are declared as `T`            |
| `if c then 1 else v.f endif`, and `match`  | Accepted | Error       | The branches are of one type `T`          |
| `Q(v.n)`, `v.update(\|w\| w.f = v.n)`        | Accepted | Error       | `v.n` is not a literal: use `as Float`    |

These stay legal:

- `Q(1)` and `Q(-1)`, since the declaration of `Q` asks for a `Float`.
- `v.f == 1`, `v.f + 1`, `1 == 2.5` and `w.f += 1`, since an operator on numbers has a version for each kind.
- `V { of: Some(1), .. }` where `of` is declared as an `Option<Float>`. The declaration of `V` asks for the `Float`, and
  the `1` is a literal.

`[v.n, v.f]` is an error already.

## How

A literal has to be told apart from a value even when it is inside another expression, as in the last case above. Once
`Some(1)` has been built, its type is `Option<Nat>`, as is that of `Some(v.n)`. So the type that a place asks for should
be passed down to the expression that is evaluated for it, and a literal should widen when it meets that type. The
types that values are found to have can then be compared strictly everywhere.

In `constructo-runtime/src/query/eval.rs` the places are `common_kind`, `element_of`, `branch`, `part_fits` and
`set_path`. In `types.rs` they are `unite` and `compatible`. In `src/query/typed_check.rs` they are `together`,
`branch_type`, `element_type` and `fits`.

## To decide

- Whether `Q(five)` is legal, where `five` is a const that is a `Nat`. A document accepts it, by
  [decision 13](../../../decisions/0013-const-references-and-their-types.md).
- Whether `Q(1 + 1)` and `Q(if c then 1 else 2 endif)` are legal. Neither is itself a literal, though both are made of
  literals.
- Whether a method can ask for a type, as `v.of.unwrap_or(1)` and `v.fs.contains(1)` might, where the type of the
  receiver is known. Also `1 in v.fs`, and a range such as `v.f in (1..3)`.
- Whether documents should follow the rule too. That would make `[1, 2.5]` an error in a document, so it is a change of
  the format and a task of its own.

## Also

Update the part on numbers in the [spec of the query command](../../../specs/query-command.md), the changelog, and the
consequences in decision 73, which name what does not follow the rule yet.
