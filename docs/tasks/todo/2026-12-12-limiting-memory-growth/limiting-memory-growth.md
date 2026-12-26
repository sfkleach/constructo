# Task: Limit the growth of memory with a running total of live nodes

## Direction, 2026-12-23

This takes precedence over what follows, which was written for a narrower aim.

- **There is to be a single, global limit on memory consumption,** and no more limits that are poor guesses at one.
- **It is to be done as a proper refactoring,** which removes the limits that the global one makes unnecessary. It is
  not one more limit added beside them.
- So the limit is not a ratio, and a `where` clause has no memory limit of its own.

The limits as they stand, by what each one protects. The refactoring has to decide the fate of every one.

| Limit                                                              | Protects       | Does a memory limit replace it?        |
| ------------------------------------------------------------------ | -------------- | -------------------------------------- |
| `MAX_TYPED_NODES`, `DEFAULT_VALUE_LIMIT`, `DEFAULT_INFER_LIMIT`    | memory, time   | Probably                               |
| The `regex` size limit, 10 MiB                                     | memory         | Probably                               |
| `MAX_NUMBER_DIGITS`                                                | memory, time   | For memory, but not for time           |
| The nodes that wait on the stack of a `walk_match`                 | memory         | Yes                                    |
| The visits of a `walk_match`, `--walk-factor`                      | time           | No: `\|n\| [n]` never ends and never grows |
| `MAX_DEPTH`, `MAX_JSON_DEPTH`, `MAX_XML_DEPTH`, `MAX_GROUP_DEPTH`  | the call stack | No: an overflow crashes the process    |
| `MAX_TYPED_NESTING`, `MAX_TYPE_DEPTH`                              | the call stack | No                                     |

## Overview

Keep a running total of the nodes that are alive, raised when a value is built or copied and lowered when it is dropped,
and let the query evaluator stop with an error when the total passes a limit. This curbs unbounded growth wherever it
comes from, where the limits of `walk_match` (decision 67) only curb the growth of one walk, and only by its children.

The measure is the sum of the lengths of the `Vec`s inside values. Every element of a `Vec<Value>`, `Vec<Member>` or
`Vec<Argument>` is one node, so the sum is the number of nodes that are not the root of a value, which is what
`nodes()` in `src/query/eval.rs` counts by walking. It leaves out the bytes of strings and names, which step 3 deals
with.

## Background

A `Value` is 64 bytes: a `Pos` of 8 and a `ValueKind` of 56, whose width is set by its largest variant, `Tagged`. Its
recursion goes through `Vec`, which is what gives it a fixed width, so the `Vec`s hold the structure of a value. The
rest of its heap storage is small `String`s: the text of each literal, each constructor name and each member name.

The evaluator holds values as owned trees, so a value that is used twice is copied: `[n, n]` makes two whole copies of
`n`. That is where the growth comes from. Decision 67 limits a walk to `--walk-factor` times the nodes of its input,
both in the values that it visits and in the nodes of the children that wait on its stack, and calls those limits a
stop-gap for shared immutable nodes, `let` and cached sizes.

## What the present limits miss

- **A closure that doubles in its own text.** A single closure such as
  `|n| [{ a: { a: n, b: n }, b: { a: n, b: n } }]`, nested to any depth, builds the whole value before the walk counts
  it. That is exponential in the text of the query only, and decision 67 records it as a consequence.
- **Strings.** A string is one node however long it is, so a closure that doubles a string passes every limit of the
  walk. This is a hole in the released v0.2.1, at the default factor. With an input of an array of `"ab"` and
  39 zeroes, which is 40 nodes and so a budget of 80,

  ```
  constructo query -e '#values.walk_match(|v| [[v[0] + v[0]]]).count()' s40.values
  ```

  doubles the string at each of up to 80 steps, while each child is an array of one string, which is two nodes. Under
  a cap of 2 GB it aborts after 15 s. With `--walk-factor=40`, `|s| [s + s]` on the string `"ab"` alone does the same.
- **Growth outside `walk_match`.** The limits belong to the walk. Nothing bounds the memory of the rest of a query.

## Proposal

### Step 1: A `Vec` that keeps the running total

Replace each `Vec` in `Value`, `ValueKind` and `TaggedBody` with a wrapper that adds its length to a running total when
it is made, adds it again when it is cloned, and takes it away when it is dropped.

- **Clone and drop are where the cost is.** A deep copy, as in `[n, n]`, makes new `Vec`s, so the total is raised
  exactly where memory is spent. The cost is O(1) for each `Vec`, beside a copy that is already O(n).
- **No mutation may get past the total.** The wrapper must not hand out `&mut Vec`, or a `push` or `truncate` would
  change the length without changing the total. It needs a small API of its own for the changes that are made, such as
  the ones in `update`'s `set_path`, and gives read access through a slice.
- **The total is thread-local.** That is cheap, but a value that is dropped on another thread from the one that made it
  would leave both totals wrong, and could take one below zero. Find whether any value crosses threads, and say in the
  wrapper's documentation that it must not. The other choice, a relaxed global atomic, is safe across threads but is
  paid for by every user of the library.
- **It counts every live value in the thread,** the inputs, the consts and the defaults included, and not the values
  of one walk. That is what bounds memory, but it means the limit is of the whole run.

### Step 2: Check the total in the evaluator

`Clone` cannot return an error, so the total is compared with the limit where the evaluator can fail: after it builds
an array, a record, a constructor or a string.

- **The overshoot is one construction.** A check after each construction lets at most one more be made, which is at
  most the number of its parts times the size of what it copies. That is bounded by the text of the query, where the
  doubling in a closure's own text is exponential in it now.
- **The limit is a ratio,** as decision 67 requires: some factor times the nodes of the input that has been read so
  far, or a fixed cap if the inputs being lazy makes a ratio unworkable. Decide which, and its name and default.
- **It may replace the stop-gap.** With a limit on the whole run, the limit on the nodes that wait on a walk's stack,
  and perhaps the limit on visits, become backstops or go. Decide which stay, and update decision 67.

### Step 3: Strings

A sum of the lengths of `Vec`s never sees a string grow. Either count the bytes of strings in the same total, or keep a
separate cap on the length of a string that the query builds. Counting bytes is one mechanism for both, but it mixes
two units in one total, so its limit has to be stated in bytes or in some other single unit.

## Questions to settle first

- **The public API.** The `Vec`s are public fields of `Value` in `constructo-runtime`, so replacing them breaks code
  that matches on them or builds values with struct literals, including users' code. That needs a minor version, or
  the count has to be kept somewhere that is not public. The evaluator's own `Item` cannot hold it, since the copies
  are made at the level of `Value`.
- **Whether strings count in the total** or have their own cap, as in step 3.
- **The unit and the default of the limit,** and how it relates to `--walk-factor`.

## Relation to other work

- **Decision 67** names shared immutable nodes, `let` and cached sizes as the real fix. A size cached for each node says
  how big a value is before it is copied, so it can refuse in advance, and sharing removes the copy. The running total
  does neither: it is a safety net for the whole run, after the fact. It stays useful when sharing arrives, since it
  bounds what is alive however it came to be, so the two are complementary.
- **`docs/tasks/todo/2026-10-21-const-reference-limits/`** limits the size of consts, which can also stand for values
  much larger than their text.
