# Task: Read the inputs of `query` one value at a time

## Overview

`#values` is a lazy iterator, and the spec says so, but the inputs behind it are not read lazily. Each input, a file or
the standard input, is read whole, to the end, before its first value is parsed. So `query` cannot be used on a stream
that does not end, or on one whose consumer should stop early: `#values.take(1)` waits for the whole of the input.

The runtime already has what is needed. `constructo_runtime::reader::Reader` returns the values of a stream one at a
time, as each `;` arrives, and is tested against reads that split a value anywhere. The `query` command does not use it.

## Background

Found while answering a review of the change that removed `len()` from strings (PR 34), which first looked like a
question about when a typed query is checked. Both of these hang until they are killed, where each should print a
value at once:

```
yes 'Login { password: "x" };' | constructo query --stdin -e '#values.take(1)'
yes 'Login { password: "x" };' | constructo query --stdin -e '#values.take(1)' accounts.types
```

- **Untyped,** `query_files` in `src/main.rs` reads each input with `read_to_string`, in a closure that `stream_of`
  calls when `#values` reaches that input. So the reading is lazy from input to input, as the spec says, and no finer.
- **Typed,** `query_typed_files` calls `read_sources`, which reads every input, and then `query_typed` parses and checks
  all of the values and gives `run_typed` a complete `Vec`. The spec says that the types and every value are checked
  before the query runs, which is a stronger promise than streaming can keep.

## What to decide first

Untyped streaming is simple: give `stream_of` a `Reader` over each file and over the standard input in place of the
text. Typed streaming is not, because of what the check does with the whole of the input:

- **Types that are inferred.** Without `--type`, the type of a value is inferred, and `[1, 2.5]` is a `[Float]` since
  the elements are looked at together. A value that arrives later can change what an earlier one means.
- **Consts and generic types** are resolved with the values, as one document.
- **"An error in the inputs is found before anything is written"** would no longer hold: a later value can be wrong
  after earlier results have been written. That needs deciding, and writing in the spec.

The likely answer is that a typed query streams only when it is given `--type`, which fixes the type of every value, and
reads everything as now when it is not. That needs a decision record.

## Proposal

1. Untyped: read each input through `Reader`, with the standard input as a stream, so that `#values.take(1)` on an
   endless input finishes, and a syntax error in a value is reported when that value is reached.
2. Decide the typed case, as above, and write the decision.
3. Typed with `--type`: check each value against the type as it arrives, and run the query on it.
4. Keep the memory of the run bounded by a value and not by an input, which is the point of the task.

## Tests

- `yes '1;' | constructo query --stdin -e '#values.take(1)'` ends, in both modes, within a time limit.
- A syntax error in the fifth value is reported after the first four have been written, and the exit code is 1.
- A value split across two reads is read as one value.
- The functests that rely on an error in the inputs being found before any output are looked at one by one, since some
  of them will need to change with the decision.

## Specs to change

[query-command](../../../specs/query-command.md), where the untyped and typed modes are described, and decision 44,
which describes them too.
