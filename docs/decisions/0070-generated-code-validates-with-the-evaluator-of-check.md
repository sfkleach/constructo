# 0070 - Generated code validates with the evaluator of `check`, 2026-12-24

## Issue

**Fork.** The code that `codegen` writes has to judge a `where` clause as `check` does, with the same messages. A clause
is an expression of the query language, which `constructo` evaluates and which the generated code, in the program's own
crate, could not.

## Factors

- **The two must not disagree** about which values are valid.
- **The query language is large:** iterators, closures, `match`, `walk_match`, dates, regexes and consts.
- **Numbers in a clause are unbounded,** and in the generated types are `u64` and `i64`.
- **An adopted type is opaque** to the generated code.
- **`constructo-runtime` was the syntax layer only,** and small.

## Decision

- **The evaluator moves into `constructo-runtime`,** hidden from its public API, and `constructo` uses it from there.
- **The generated code describes its types as data,** a `Schema`, and gives the validator the tree of a value, which a
  reader has and which the writer makes. The text of each `where` and const is read when the program runs.
- **The description is not the text of the types files,** which could only be used with the resolver of names and with
  the checker, to infer the types of consts.
- **A failure does not say where the `where` is,** as `check` does. The program that reads a value need not have the
  types files, and naming them would put the folders of the machine that ran `codegen` into the code. The message has
  the constructor and the text of the clause, which are enough to find it.

## Consequences

- There is one implementation of what a `where` means, and adopted types need nothing extra.
- The runtime is larger by some thousands of lines, and depends on `num-bigint` and `num-traits`.
- Validating is slower than code written for the clause would be, and validating a value that the program built costs a
  walk and a copy of it.
- A reader builds a value before it validates it, so the `from` function of an adopted type sees values that the `where`
  refuses.
- The structures of `Schema` are written out by generated code, so a field cannot be added to one without breaking code
  that was generated before.

## Options and Outcome

1. **Run the evaluator. Chosen.**
2. Translate each clause to Rust.

## Pros and Cons of Options

### Option 1: run the evaluator

- Pros: the same judgement by construction, and every part of the language from the start.
- Cons: a larger runtime with more dependencies, and slower validation.

### Option 2: translate to Rust

- Pros: fast, with a small runtime.
- Cons: a compiler for the query language and a second implementation of its meaning, which needs the type of every
  expression, wider arithmetic than the generated types have, and a way into adopted types.

## Additional Notes

Translation can be added later, clause by clause, behind the same `validate()`, with the evaluator to test it against.
