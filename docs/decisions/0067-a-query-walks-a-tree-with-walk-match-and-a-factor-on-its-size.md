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
  since the query finds it as it finds one that is written: with `enum Node = Leaf, Branch(left: Node, right: Node);`,
  whose default is the one node `Leaf`, `Branch()` is three nodes, not one, and a walk that visits its two default
  leaves stays within the budget. In the same way a const counts
  as the nodes of its value, not as one for its name, since the query sees into it: `tree;` walks as the tree that
  `tree` names. Each const is counted once however often it is used, and the count saturates, since a chain of consts
  that each use the one before twice stands for a tree too large to count; limiting such a const is the business of
  `docs/tasks/todo/2026-10-21-const-reference-limits/`. *Changed after review:* the first version counted the name.
  It is not counted as `check` counts nodes against its own limits.
- **The children that wait to be visited may not have more than that many nodes between them either.** The visits alone
  do not bound the memory of a walk, because a value is a tree of its own parts and a child that the closure gives is
  held, whole, until the walk visits it. The closure `|n| [{ a: n, b: n }]` makes one child at each step, so it visits
  few values, but the value doubles each time and memory runs out within about twenty steps. The closure `|n| [n, n]`
  makes no child larger than its input, but it leaves a full copy waiting at every level that it goes down, so the
  memory grew with the square of the input until the visits ran out: 3 GB for an array of 4,000 zeroes. So the walk
  keeps the total of the nodes of every child on its stack, adding each child when the closure gives it and taking it
  away when it is visited. All the children that the closure gives for a visited value are made and counted before any
  of them is yielded, so the closure is never given a child that is already too large, and a later child that is too
  large, or that fails, stops `take` or `find` before it receives an earlier valid one. What the closure builds within
  one step is counted only when it gives it, after it is built, as the Consequences say. That is less lazy than
  `flat_map`, which stops before a bad element. A lazy stream of children would keep its closure's environment alive as
  well, and with it an owned copy of each bound value, such as `n` in `|n| [0, 0].iter().map(|_| n)`, at every level,
  which the limit could not count, so the children stay eager until values are shared. A closure that only picks out
  distinct parts of its node can never pass this, since what waits is then separate parts of the input, which together
  are no bigger than it. *Changed after review:* the first version limited each child on its own, which stopped the
  doubling but not `[n, n]`.
- **A walk that passes either limit is an error of the run,** and the message says what happened and what to do: that
  the walk visited more than `factor × nodes` values, or that it holds more than that many nodes waiting to be visited,
  in which file and where, and that `--walk-factor` can be raised if the query builds new values.

## Consequences

- **This is a stop-gap.** The limits count nodes and sizes because the evaluator holds a value as an owned tree, so a
  value that is used twice is copied: `[n, n]` holds two whole copies of `n`, where in C# or Go it would hold two
  references to one object, and the problem would arise only in printing it. The real fix is reference semantics: the
  evaluator holds immutable nodes that are shared rather than copied, so `[n, n]` costs two references whatever the size
  of `n`. Since a node never changes, it can never come to refer to itself, so counting references is enough, and no
  collector is needed. A `let`, planned for both the query language and the value language, then lets an author name a
  value once and use it many times, and with sharing each use is free.
  - **Sharing saves storage, not work.** A walk or a print of `[n, n]` still goes through the expanded tree, so a limit
    on the visits stays. Each limit will have to say whether it counts nodes expanded, which is the cost of walking and
    printing, or shared, which is the cost in memory.
  - **Caching takes most of the work away again.** Since a shared node never changes and the query language has no side
    effects, a result computed from a node can be kept with it, in a field that is filled when it is first asked for.
    The expanded size of a node is one more than the sizes of its children, so with each size kept the expanded size of
    any value costs one pass over its shared nodes, which makes the limits on expanded size cheap. A hash kept in the
    same way makes equality quick, and the result of a `walk_match` closure, which is pure, can be kept for each node
    that it is given, so `|n| [n, n]` works out the children of `n` once. What caching cannot shorten is a result that
    is the expansion itself, such as printing `[n, n]` or the stream that a walk yields, so a limit on visits stays for
    those.
  - **Sharing lets the children of a node be lazy.** A closure's environment then holds references, so a stream of
    children that waits on the stack costs little, and a walk can stop before a later child is made, as `flat_map` does.
  - **The details of the cache are for when it is built.** For reusing work on shared nodes the identity of a node is
    enough. Every duplicate that comes from a `let` or from using a variable twice is the same node, not an equal one,
    so it is found without comparing anything, and the question of spelling does not arise. That is most of the
    duplication, so the outcome depends little on the choice below. A structural hash goes further, and finds equal
    values that were written twice rather than shared, so that they can be merged, but a match of hashes has to be
    confirmed by comparing the values. Only there does the hash have to agree with an equality: an untyped `Value`
    compares by spelling, a typed one by meaning, so that `…14:30+01:00` equals `…13:30Z`. The cached fields belong in
    the evaluator's shared node and not in `Value`, whose public fields could be changed under them.
  - **In the value language a `let` is a local const,** and it has the problem of
    `docs/tasks/todo/2026-10-21-const-reference-limits/`: `let b = [a, a]; let c = [b, b]` doubles at each step. Every
    conversion that expands it, as to JSON or XML, needs the same limits on the expanded size.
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
- The memory of a walk is bounded by the budget, as well as the time: what it holds waiting is at most
  `factor × nodes`, and 8,000 zeroes walked by `|n| [n, n]` now stop at under 10 MB.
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
