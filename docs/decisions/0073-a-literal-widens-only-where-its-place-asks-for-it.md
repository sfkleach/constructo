# 0073 - A literal widens only where its place asks for it, 2026-12-31

## Issue

In a query, a number that is written can stand for one of a wider kind: `1` can be given for a `Float`. This is a
**Fork** over when it does so. The question came up because the check of a query with `--type` accepted
`Some(v.f) == Some(1)`, where `f` is a `Float`, and the query then failed as it ran.

## Factors

- Widening is a limited convenience. It is for a place that is declared to hold an `Int` or a `Float`, and is given a
  literal of a narrower kind.
- A type parameter does not ask for a type. The elements of `[1, v.f]` are of one type `T`, which cannot be both `Nat`
  and `Float`. In the same way `Some(...)` does not constrain the type of what it is given.
- The operators on numbers are overloaded. `==`, `<`, `+` and the others each have a version for `Nat`, one for `Int`
  and one for `Float`, and each version declares the type of its operands.
- The check before a query runs, and the query as it runs, must follow one rule.

## Options

1. A number widens wherever it meets a wider one.
2. A number widens only if it is a literal, and only where its place is declared to hold a given wider type.

## Decision

Option 2. A place is declared to hold a given type if it is a part of a constructor whose declaration says so, or an
operand of an operator on numbers. So `Q(1)` is legal where `Q` is declared to hold a `Float`, and `v.f == 1` is legal
because it is the `==` of `Float` that is used. The operators need no exception to the rule.

On values that are not numbers, `==` compares two values of one type `T`, and asks for no given type. So `Some(1)` is an
`Option<Nat>`, and comparing it with an `Option<Float>` is an error.

Option 1 lets a type that is asked for in one place reach into an expression somewhere else. Type checking would then
pass because of the context where it should fail, and real type errors would be missed.

This is about the expressions of a query. The typing of documents is as in
[decision 10](0010-typing-rules-for-data-values.md), by which the document `[1, 2.5]` is a `[Float]`.

## Consequences

- `Some(v.f) == Some(1)`, `{ a: v.f } == { a: 1 }`, `v.f in [1, 2]` and `Pair(1, 2).0 + v.f` are errors. The literal has
  to be written as `1.0`. With `--type`, these are found before the query runs.
- Some places do not follow the rule yet. The elements of an array, the parts of a constructor that share a type
  parameter still widen to each other, as does a literal that is a branch of an `if` or a `match`, and a value that is
  not a literal still widens to its place. The task
  [Widen only literals in queries](../tasks/todo/2026-12-31-query-widen-only-literals/query-widen-only-literals.md)
  is to change them.
