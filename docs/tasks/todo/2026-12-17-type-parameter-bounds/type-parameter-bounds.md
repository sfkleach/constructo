# Task: Bounds on type parameters

## Objective

Let a generic type say what its type parameters must support, as Rust's `T: Ord` does, so that a `where` clause
on a generic type can use operations that only some types have:

```
enum Range<T: Ord> = Range(lo: T, hi: T) where lo < hi;
```

## Motivation

While designing the `where` clause (`docs/tasks/done/2026-12-03-where-clause/`) it was decided that a `where` on a generic
type is checked once, with its type parameters unknown, so it must be good whatever type is chosen. This is the rule
that generic consts already follow. It is sound, and it gives codegen a `validate` method that needs no bounds. But it
means `lo < hi` is refused on `Range<T>`, since `<` works only on numbers, strings, and dates and times, and `T` may be
`Bool` or a record. Today the workaround is to write `NatRange` and `DateRange` separately, or to put the constraint on
the uses of the generic type instead.

The alternative of checking the `where` at each use, as C++ templates do, was rejected: the errors appear far from
their cause, and the generated Rust would need bounds that the types never declared.

## To decide

- Which bounds exist. `Ord`, for `<` and the other comparisons, is the one that motivates the task. Whether others
  are needed, such as one for arithmetic, and whether they are named after Rust's traits.
- The syntax, inline (`<T: Ord>`) or in a separate clause, and how several bounds are combined.
- How a bound is checked where the type is used, such as `Range<Bool>`, and what the message says.
- How bounds map to the generated Rust, in the `struct`s, the codec, `validate` and `DefaultValue`.
- How bounds interact with the defaults of types and with generic consts.
- Whether the query language needs to know about bounds, beyond checking a `where`.
