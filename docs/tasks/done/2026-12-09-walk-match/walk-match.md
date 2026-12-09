# Task: Add walk_match to the query language

## Objective

Let a query walk a recursive value, such as the quiz of lesson 04, to a depth that the query does not know:

```
constructo query --project=. -e \
  '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thing, .. }| thing)' quiz.values
```

The design is in [decision 67](../../../decisions/0067-a-query-walks-a-tree-with-walk-match-and-a-factor-on-its-size.md).
The change is meant for the release 0.2.1.

## Plan

1. **Name and check.** `walk_match` is a method of an iterator, taking one closure whose parameter may not match.
   `src/query/check.rs` adds it to `stream_method` as `Arg::RefutableClosure`, with the result of an iterator, and
   the closure's body must give an array or an iterator. An array is walked with `iter()`, which the decision
   is changed to say.
2. **Typed check.** In `src/query/typed_check.rs` the result has the type of the elements, and when the closure's
   array has a known element type that is not the type of the elements, the query is refused before it evaluates
   any value.
3. **Walk.** In `src/query/eval.rs`, for each value of the input: count its nodes, set the budget to the factor times
   that count, and walk it lazily, pre-order and depth first, with a stack of the children still to be visited. The
   children of a node are found when the walk next asks for it, so `take` and `find` do not run the closure early.
   A node that does not match the pattern has no children. Passing the budget is an error at the value that the walk
   started from, which says what to raise.
4. **The factor.** `--walk-factor=N` of `constructo query`, a whole number of at least 1, with the default 2. It
   reaches the evaluator in the way that the types do, as a setting for the duration of the run.
5. **Tests and examples.** Unit tests in `src/query/tests.rs`: the quiz, the order, laziness, a node with no match,
   a closure that grows without end, the factor 1 and the factor raised, and the errors of the checks. An example
   in `syntax/examples/query/valid/`. A functional test of the command.
6. **Documents.** The spec `docs/specs/query-command.md` and the changelog. A line in lesson 04a's things to try, that
   lists every guess of the quiz with a query, waits for the release, since the lessons are written for what is
   published.

## Decisions made on the way

- The count of nodes is of every value in a tree: a number, a string, a date, an array, a record, a constructor and
  each of their parts, each as one node. `check` counts nodes in its own way for its limits, and this does not
  reuse that count.
- The default factor is 2.
- The typed check compares the items of an array that is written in the closure with the type of the node, since such
  an array has no type of its own in the checker. A child of the wrong type is found before the query evaluates
  any value only when the type of the values is known.
