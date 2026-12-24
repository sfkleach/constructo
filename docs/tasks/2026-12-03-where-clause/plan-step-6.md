# Plan for step 6: validation in generated code

This step lets `codegen` accept a schema that has a `where`. It implements decisions 3, 17 and 21 of
[where-clause.md](where-clause.md): the generated types gain `validate()`, the generated readers call it unless
`--no-validate` is given, and the defaults that a codec fills in are validated.

## How the generated code judges a value

The generated code has to make the same judgement as `check`, with the same messages. There were two ways to do that, and A was chosen on 2026-12-24.

### A. Run the evaluator of `constructo` (chosen)

The evaluator, the parser of queries and as much of the typed checker's support as they need move from `constructo` to
`constructo-runtime`. The generated file describes its types to the validator. `validate()` writes the value as a tree,
as the codec's writer already does, and gives the tree to the same validator that `check` uses. A reader gives it the
tree that it has just parsed.

- There is one implementation of what a `where` means, so the two cannot disagree, and the messages are the same.
- Adopted types need nothing extra, since their writers already turn them into trees.
- A `where` can use everything that a query has, from the first release.
- The runtime grows by some thousands of lines, and depends on `num-bigint`, which the evaluator uses for exact numbers.
- Validating is slower than code written for the clause, and `validate()` on a built value costs a walk and a copy of it.

### B. Translate each clause to Rust (not chosen)

`codegen` writes a Rust expression for each clause, as in `if !(self.lo < self.hi)`.

- Validating is fast, and the runtime stays small.
- It is a compiler for the query language: iterators, closures, `match`, `walk_match`, struct update, the methods of
  dates, `=~` and consts, with Rust's ownership rules to satisfy. It needs the checker to record the type of every
  expression, and has to refuse or interpret the parts that the types leave unknown.
- There are two implementations of the semantics. `Nat` and `Int` are unbounded in a clause but `u64` and `i64` in the
  generated types, so arithmetic has to be done in a wider type to give the same answer.
- A translated clause cannot see into an adopted type, so the value has to be converted back first.

Speed is the case for B. It can be added later, clause by clause, behind the same `validate()`, with A as the
judge in tests. The note in the task that `char_count()` must translate to `chars().count()` supposes B, and does not
apply to A.

## What the program sees

```rust
impl shapes::Span {
    pub fn validate(&self) -> Result<(), constructo_runtime::validate::Violation>;
}
```

- `validate()` is on every generated `struct` and `enum` of the declarations, and checks the whole value, inside out. It
  stops at the first failure. A type with no `where` anywhere inside it answers `Ok(())` at once.
- `Violation` has the message, the place of the `where` in its types file, and the path to the value that failed. It
  implements `Display` and `std::error::Error`.
  The place of the `where` was taken out again in step 7, since a compiled program need not have the types files.
- A reader reports a violation as a `codec::Error`, with the position in the text, as other errors of reading are.
- `write` does not validate.

## Stages

### 6a. Move the evaluator

Move what validating needs into `constructo-runtime`, hidden from its public API as `iregexp` is. `constructo`
re-exports it. No behaviour changes, so the existing tests are the check. This is the largest diff of the step, and is
worth a commit of pure moves where possible.

### 6b. A validator that stands alone

A public `validate` module in the runtime that is built from a description of the types, a `Schema`, and takes a tree
and a type. The consts of the run are already validated by `constructo`, so it does not repeat that.

The description is data that `codegen` writes as Rust, and not the text of the types files. The text could only be used
with the resolver of names, and with the checker to infer the types of the consts, and the runtime has neither. Only the
text of each `where` and of each const is read while the program runs.

### 6c. `validate()`

Generate it, with the `Schema` in the file, prepared once. Remove the refusal of a schema that has a `where`. A file
for a schema with no `where` holds no `Schema`.

### 6d. The readers

`codec.read`, `read_all` and the stream reader validate, including the defaults that they fill in (decision 17).

### 6e. `--validate` and `--no-validate`

`--validate` is the default. The setting is `validate` in a new `[codegen]` table of the settings file. With it off, the
header of the file says so.

### 6f. Documents

The specs for codegen-command and config-file, decision 69, a record of the choice above, and the CHANGELOG.

## Testing

The harness in `tests/codegen-harness` reads the same good and bad values that `check` is tested with, and compares the
messages. It also builds values in Rust, including ones that no reader would accept, and calls `validate()`.
