# 0067 - A query walks a tree with walk_match, within a factor of its size, 2026-12-09

## Issue

**Fork.** A query can follow a path whose length is written into it, such as `q.yes.yes.thing`, and can match a nested
pattern, but it cannot walk a recursive type to a depth that the query does not know. The language has no recursion,
no named functions and no loops, so "every `Answer` in the quiz of lesson 04" cannot be asked. The decision is how to
add the walk, and how to stop a walk that never ends.

The record is of a **proposal**, written before the code. The implementation is a task of its own.

## Factors

- **Decision 44's shape stays.** The language is a Rust-like set of closures, adaptors and patterns over a lazy stream.
  A walk should be one more adaptor, not a new kind of construct.
- **The user knows the shape of the tree and the engine does not.** `Node` has the children `yes` and `no`, and another
  type has others. The query has to say where the children are.
- **A closure's parameter must always match,** except in `filter_match`. A leaf, such as an `Answer`, has no `yes`, so
  `|n| [n.yes, n.no]` fails on it.
- **A closure can build values,** so `|n| [n]` or `|n| [n, n]` makes a walk that never ends, and a limit is needed.
- **Limits are ratios.** A fixed count is a guess in the dark, since the right size depends on the input. The
  principle of the project, and `--default-limit` and `--infer-limit` of `check` are the counts that
  this one is not.
- **Inputs are lazy.** A file is only parsed when the query reaches it, so nothing may need the size of the whole
  input before the first value is read.

## Decision

**`walk_match` is an adaptor of an iterator,** and its closure takes a node to the array of its children. An array is
walked with `iter()`, as it is for the other adaptors:

```
#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thing, .. }| thing)
```

gives every guess in the quiz. The items are, in order, each input value and then everything that the closure finds
under it. That is the reflexive transitive closure of `T -> [T]`.

- **The parameter is a pattern that may not match,** as in `filter_match`. A value that does not match has no children,
  so the leaves need no arm of their own. The pattern is a convenience and is not required: a plain name is a pattern
  that always matches, and the closure then deals with the leaves itself, as
  `walk_match(|n| match n { Question { yes, no, .. } => [yes, no], _ => [] })`.
- **A missing field is not read as "no children".** `|n| [n.yes, n.no]` is still an error on an `Answer`, as it is
  anywhere, so that a misspelt field is found and a typed query keeps its guarantee.
- **The order is pre-order and depth first,** the order in which the tree is written, and the result is lazy, so
  `take` and `find` stop the walk early.
- **The closure returns an array of the type it took,** `T -> [T]`. Both children of a `Node` are a `Node`. A type
  with children of different types holds them in an enum. In a typed query whose type for the values is known, as
  with `--type`, this is checked after the input is validated and before the query evaluates any value: each child of
  an array that is written in the closure, or of each branch of an `if` or `match`, is compared with the type of the
  node. Otherwise nothing checks it, and a child of another type is walked like any other.
- **There is no plain `walk`,** which would force a `match` with an arm for the leaves into every closure. The suffix
  `_match` says that the parameter may not match, as it does in `filter_match`, and not that a pattern is required.

**A walk may visit at most a factor times the number of nodes in the input value that it started from.**

- **The count is per input value.** It is made when the value has been parsed, in one pass, and only if the query
  uses `walk_match`, so the inputs stay lazy and a query that does not walk pays nothing.
- **A factor of 1 allows the walks that only pick out distinct parts of their argument,** which visit each node at most
  once. Anything over that is a closure that builds values or returns the same child twice.
- **The factor is an option of `query`, `--walk-factor=N`,** a whole number of at least 1. The default is small, so that
  a little duplication such as `[n.yes, n.yes]` is allowed and `|n| [n, n]` still stops within a few steps. The default
  is 2. A node is every value of the tree: a number, a string, a date, an array, a record, a constructor and each of
  their parts, each counted once. In a typed query this includes the default of an argument that is left out of a tuple,
  since the query finds it as it finds one that is written: `Branch()` of `Branch(left: Node, right: Node)` is three
  nodes, not one, and a walk that visits its two default leaves stays within the budget. It is not counted as `check`
  counts nodes against its own limits.
- **A child that the closure gives may not have more than that many nodes either.** The visits alone do not bound the
  work, because a value is a tree of its own parts and `{ a: n, b: n }` holds two copies of `n`. The closure `|n| [{ a:
  n, b: n }]` makes one child at each step, so it visits few values, but the value doubles each time and memory runs out
  within about twenty steps. All the children that the closure gives for a visited value are checked before any of them
  is yielded, so a value is never made from one that is already too large, and a later oversized child can stop `take`
  or `find` before it receives an earlier valid one. A closure that only picks out parts of its node can never pass
  this, since a part is no bigger than the whole.
- **A walk that passes either limit is an error of the run,** and the message says what happened and what to do: that
  the walk visited more than `factor × nodes` values, or that a value in it had more than that many nodes, in which
  file and where, and that `--walk-factor` can be raised if the query builds new values.

## Consequences

- **This is a stop-gap.** The limits count nodes and sizes because a value is an owned tree that is copied, and
  because a query has no storage of its own to run out of. A DSL deserves what a scripting language has, a heap that
  the language manages, with values shared instead of copied, and with limits on that storage instead of on what the
  query happens to visit. When there is such a heap, the factor and the size check give way to it.
- A walk of any recursive type is one adaptor, and it composes with `filter_match`, `map`, `count` and the rest. The
  depth of a tree is not asked yet, since the language has no way to carry a depth down, but its size is
  `walk_match(...).count()`.
- The limit grows with the data. A closure that picks out distinct parts of its node can never reach it. Overlapping
  selections can: for `A { x: B { x: C } }`, returning `[B, C]` for `A` and `[C]` for `B` visits `C` twice, which is 4
  values against 3 nodes, so factor 1 is not a guarantee for them. A closure that grows without end is stopped,
  whether it grows deep or wide.
- **Accepted cost:** a closure that makes data from almost nothing, such as counting from `0` to `10` with
  `|n| if n < 10 then [n + 1] else []`, has a one-node input and so fails. `walk_match` is for walking trees, not for
  generating sequences, and the error says which option to raise.
- The count of nodes is one more pass over each input value that is walked, and over each child that the closure
  gives. It is linear, and each child has been copied already, which is as large.
- **The size of a value that the closure builds is found after it is built.** A single closure that nests the doubling
  in its own text, such as `{ a: { a: n, b: n }, b: { a: n, b: n } }` to any depth, still makes that much before the
  check. That is exponential only in the text of the query, which was so before `walk_match`. A size that is kept with
  each value, so that the size of `{ a: n, b: n }` is known before it is copied, would bound that as well. It cannot be
  kept in `Value`, whose fields are public and can be changed by a program, so it would be in the query's `Item`, and
  every constructor of the evaluator would check it. That is a later step, together with the limits on consts of
  `docs/tasks/todo/2026-10-21-const-reference-limits/`, which count the expanded size in the same way.
- The language still has no recursion. A walk is the one place where it iterates without a bound written in the query.

## Options and Outcome

For the walk, **`walk_match` with a closure** was chosen. For the limit, **a factor on the size of the input value** was
chosen.

## Pros and Cons of Options

### A built-in `descendants()` of a value

- Pros
    - Nothing to write: the query does not say where the children are.
    - It always ends, since it only picks out parts of a value that is finite.
- Cons
    - It walks every field, so it also finds the `submitted` and `tally` records and the strings, and the query must
      filter them out. It cannot follow only `yes` and `no`.
    - It cannot walk a structure that the query computes, as a closure can.
- Interesting
    - It could be written with `walk_match`, as a walk of every child of any value, if the language could say "every
      child".

### A plain `walk` with a closure that always matches

- Pros
    - It is the same as the other adaptors, in which the parameter must match.
- Cons
    - Every closure needs an arm for the leaves, `_ => []`, which is noise in all uses of it.

### A limit of a fixed number of values

- Pros
    - It is simple, and it is the form of `--default-limit` and `--infer-limit`.
- Cons
    - The number is a guess in the dark. Too small, and a big quiz fails. Too large, and `|n| [n, n]` takes hours to
      reach it.

### A limit on the depth of the walk

- Pros
    - A depth is easy to explain.
- Cons
    - It does not stop `|n| [n, n]`, which grows exponentially while it is only a little deep.
    - A deep tree, such as a long list written as nested constructors, is refused for being deep, although it is small.

### A factor on the size of the whole input

- Pros
    - A single number for the whole query.
- Cons
    - The size is not known until every input has been parsed, so the first result waits for the last file, and
      `#values.take(1)` can no longer stop early.

## Additional Notes

This follows [decision 44](0044-queries-are-rust-like-expressions-over-a-stream-of-values.md), which says of the
language that on its own it cannot express iteration, counting or arithmetic. The lessons use a quiz tree, in
`docs/teach/04-projects/`, and the query that finds its guesses is the first test of the design.
