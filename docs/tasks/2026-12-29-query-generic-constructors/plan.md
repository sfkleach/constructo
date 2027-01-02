# Plan: the type arguments of the constructors in a query

This implements [the task](query-generic-constructors.md). The tests pass at the end of every step, so each can be a
commit.

| Step | What it does                                                          | Main file                |
|------|-----------------------------------------------------------------------|--------------------------|
| 1    | [Matches the parts with the declaration](#step-1-the-matching)        | `types.rs` (runtime)     |
| 2    | [Checks before the query runs](#step-2-before-the-query-runs)         | `typed_check.rs`         |
| 3    | [Checks as the query runs](#step-3-as-the-query-runs)                 | `eval.rs`                |
| 4    | [Measures it and documents it](#step-4-measure-and-document)          | `docs`                   |

## What the probes found

These were tried on the build of `main` at `ea6f12d`.

- **`check` joins numbers wherever they meet,** even inside other types, and even when they come from a const:
  `Pair(Box { of: five }, Box { of: 2.5 })` is legal with `const five: Nat = 5;`. So two numbers never disagree about a
  type parameter, whatever their kinds.
- **The fault is wider than the constructors.** The same mistake is written by `update` of a value that the query built,
  as in `Pair(1, 2).update(|w| w.other = "a")`, and, without `--type`, by an array of bare records, as in
  `[{ a: v.n }, { a: v.name }]`. In both, the evaluator does not know the type of a value that the query made.
- **Numbers inside a built value are misread.** `Pair(v.n, v.f).0 + 0.5`, where `n` is a `Nat` and `f` a `Float`, is
  refused as a `Nat` combined with a `Float`, though the value is a `Pair<Float>`.
- **Most values from the data have a full type as the query runs,** even without `--type`, since the check infers it.
  It is missing only where the inferred type is over the limit on its size.

## Two kinds of "not known"

The unknown type now stands for two different things, and the matching has to tell them apart:

- **Open.** Nothing fixes the type, as the `T` of `None`, `Nil` or `[]`. There is no value of that type, so any type
  suits, and it gives way to what another part says: `Pair(None, Some(1))` is a `Pair<Option<Nat>>`.
- **Not known.** There is a value and its type could not be worked out. It must not give way. If the type of `x` is not
  known, `Pair(x, 1)` is not certainly a `Pair<Nat>`, since `x` may be a `Float`.

Both count as not known to everything that asks only whether a type is known, so the existing checks stay as they are.

A type parameter for which one part is not known still has its other parts compared with each other. So
`Tri(x, 1, "a")` is refused for `enum Tri<T> = Tri(T, T, T);`, whatever `x` is.

## Step 1: The matching

In [types.rs](../../../constructo-runtime/src/query/types.rs), which both halves use:

- **The open type,** beside `unknown()`. The parameters that `inferred_type` in [lib.rs](../../../src/lib.rs) and
  `const_type` leave open become open and not unknown.
- **`unite`** gives the type that has room for two others, or none if they disagree. Numbers join, an open type gives
  way, a type that is not known stays so, and the fields of records are paired by name. A number that is written in the
  query still adapts, so `written_type` and `written` move here from `typed_check.rs`.
- **The arguments of an enum.** For each part in turn, its declared type is matched with the type that was found, and
  what it says about each parameter is united with what the earlier parts said. The result is either the type
  arguments, or the part that disagrees and the type that it should have had.

`join` and `merge` stay, since the elements of an array follow stricter rules for numbers, but an open type gives way in
them too.

Uniting a type with itself only has to find whether all of it is known, if both are the same `Rc`. A type that is not
known never counts as agreeing, even with itself, or the order of the elements of an array could change the answer. A
walk of a type takes each shared part once. Otherwise `Pair(x, x)`, nested through the patterns of a `match`, would
double the work at each level, as would an `update` deep in a type that grows.

Tests: a table of declared types, found types and results, with each case tried in both orders.

## Step 2: Before the query runs

In [typed_check.rs](../../../src/query/typed_check.rs):

- `built` returns the type arguments, and the `Ctor` case of `expr_unrecorded` puts them in the type. The type of each
  part comes from what is recorded for it, so a nested constructor is matched once.
- A part that disagrees is reported at that part, in the words that are used now for one that does not fit:
  `The argument other of Pair is given a String, which does not fit its type, Nat`.
- With a `..base`, the fields that are not replaced are matched as well, with the types that the base gives them.
- The checks of arrays, branches and `==` then see full types. Those of arrays and branches must let numbers widen
  inside the elements, written or not, or `[Some(v.n), Some(2.5)]` would become an error, although `check` accepts
  what it writes. `==` stays strict.
- The messages show the type arguments, as in `a value of Option<Nat> and a value of Option<String>`.

Tests: every row of the table in the task, with `--type` and without. Legal queries that must still pass include
`Pair(1, 2.5)`, `Pair(None, Some(1))`, `Pair([], ["a"])`, `Box { of: "a", ..Box { of: 1 } }`, `[None, Some(1)]` and
`Pair({ a: 1, b: 2 }, { b: 2, a: 1 })`.

## Step 3: As the query runs

In [eval.rs](../../../constructo-runtime/src/query/eval.rs), when the query is typed:

- **Every value that the query makes has a type.** A constructor gets its type from the matching, a bare record from
  its fields, and `None` and `[]` get an open one. A parent uses the types of its parts and does not look into their
  values again.
- **A disagreement is an error,** with the message of step 2. The elements of an array are compared in the same way, so
  `[Some(v.n), Some(v.name)]` and `[{ a: v.n }, { a: v.name }]` are refused. So are those that `collect` gathers.
- **`update`** already refuses a new value that does not fit the type of its place, so it follows. The new value can
  also fix an open type. After `Pair(None, None).update(|w| w.0 = Some(1))` the value is a `Pair<Option<Nat>>`, so
  giving `Some("a")` to the other part is then an error. A value from the data that leaves a type open is settled in
  the same way, or the new value could be misread, since an open type gives way.
- **A type that is not known** stops the query only where the answer depends on it: where it meets another type that it
  has to agree with. That can be in another part, in the same part if that uses the parameter twice, in another element
  of an array, or beside the place that `update` changes. The `T` of a `None` or a `Nil` says nothing, so it leaves no
  doubt. The error starts with `Cannot tell whether`, as it does for a default that is too large to check. It takes a
  value whose type has more than 10,000 nodes. A `where` is not stopped by it, since nothing that it makes is written,
  and a value is not refused only for having a large type.

- **A part whose type is not known says so.** It was taken to have no type, and then to have the one that its value
  suggests, so an `Empty` agreed with anything and a `1` was a `Nat`, though it may be a `Float`. Now whatever depends
  on the type stops the query: the place that an `update` changes, a part of a constructor, and the kind of a number.

Tests: the cases of step 2 with parts that only the data gives, `update`, and a value whose type is over the limit.

## Step 4: Measure and document

- **Speed.** Compare with the build of `main`: a query that builds a generic constructor for each of many values, one
  that puts a long list from the data in a constructor, and constructors nested to the depth limit. Compare a `where`
  that builds one too, since `check` and generated code run it for every value.
- **The query spec.** Remove the sentence that says that this is not checked, and say what now is.
- **The changelog.** List the queries that are newly refused, and those that give another result.
- `just functest` cases for the main errors.

### What was measured

The CPU time of the release builds of `main` at `ea6f12d` and of this branch, each the middle of three runs:

| Query                                                                   | `main` | Now    |
|-------------------------------------------------------------------------|--------|--------|
| `Pair(v.n, v.n)` for 100,000 values                                     | 1.34 s | 1.51 s |
| Two `Cons` that hold a `Pair` each, for 100,000 values                  | 1.63 s | 1.94 s |
| `Pair(v.l, v.l)`, with a list of 500,000 numbers from the data          | 0.94 s | 0.83 s |
| `Pair(x, x)` for each of 500,000 numbers in one array, then `collect`   | 1.59 s | 2.02 s |
| 100 constructors, each in the next, for 2,000 values                    | 0.93 s | 0.99 s |
| `check` of 100,000 values with a `where` that builds two `Pair`s        | 1.08 s | 1.12 s |

The times vary by about a tenth between runs. The cost is that of working out a small type for each constructor that is
built, and the long list shows that it does not depend on the size of the parts.

## Queries that will behave differently

These follow from the types being known, and go in the changelog:

| In the query                             | Now                | Afterwards                                    |
|------------------------------------------|--------------------|-----------------------------------------------|
| `Pair(v.n, v.f).0 + 0.5`                 | Is an error.       | Is a `Float`.                                 |
| `Pair(v.n, 2.5).0 + v.n`                 | Is a `Nat`.        | Is an error: the first part is a `Float`.     |
| `Some(v.n) == Some(v.f)`                 | Compares the text. | Is an error, as `[v.n] == [v.f]` is.          |
| `Pair(1, 2).update(\|w\| w.other = 2.5)` | Is written.        | Is an error, as for a `Pair(1, 2)` from data. |
| `{ a: 1 }.update(\|r\| r.a = "x")`       | Is written.        | Is an error, as for a `{ a: 1 }` from data.   |
| `[v, v.p]`, of two types                 | Is written.        | Is an error, as it is in `check`.             |

A `..base` counts with its own type, so `Cons { head: "a", ..Cons { head: 1, tail: Nil } }` becomes an error too. The
base is a `List<Nat>`, and so is the `tail` that it supplies, although the text that is written now would pass
`check`. This is how a base from the data has to be treated, whose `tail` may be any list.
