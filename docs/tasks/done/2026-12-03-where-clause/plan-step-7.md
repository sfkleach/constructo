# Plan for step 7: finishing the documents and the branch

This is the last step. It closes the follow-on work of [where-clause.md](where-clause.md) and gets the branch ready to
merge. It adds no behaviour.

## Where things stand

Most of the follow-on work was done with the steps that needed it:

- **Specs.** Type-checking, the query command, codegen, the settings file, adoptions and convert describe the feature.
- **Decisions.** [44](../../../decisions/0044-queries-are-rust-like-expressions-over-a-stream-of-values.md) has the
  additions to the query language and the loss of `len()` on strings, and
  [68](../../../decisions/0068-regex-is-a-basic-type-and-its-dialect-is-i-regexp.md),
  [69](../../../decisions/0069-a-constructor-may-constrain-its-values-with-a-where-clause.md) and
  [70](../../../decisions/0070-generated-code-validates-with-the-evaluator-of-check.md) record the rest.
- **The worked example,** [schema-as-types.md](schema-as-types.md), reads and validates with the current build.

## What is missing

- **Raw strings have no spec.** `r"…"` and `r#"…"#` work as plain strings and in literals, but
  [type-checking](../../../specs/type-checking.md) mentions raw strings only for `Regex`.
- **No decision record has raw strings.**
- **The [README](../../../../README.md) says nothing about `where` or `Regex`,** which are now much of what a schema can
  say. It also calls `constructo-runtime` small and the syntax of data-values only.
- **The description of `constructo-runtime`** in its `Cargo.toml` names the lexer, parser and printer, and not the
  validator.
- **The [non-finite values](../../todo/2026-11-21-non-finite-values/) task** does not say that it has to decide what
  comparisons in a `where` mean for them.

## Stages

Each stage is a commit.

- **7a. Raw strings.** Describe them in type-checking, after checking what each of `check`, `query` and `convert` does
  with one. Add them to decision 68, which already has the raw forms of a `Regex`, in place of a record of their own.
- **7b. The README and the crate.** A short section on `where`, with an example that is run against the build, and the
  corrections to what is said of `constructo-runtime`. Add the note to the non-finite values task.
- **7c. Review.** A code review of the whole branch against `main`, since it is large, and then fix what it finds.
- **7d. Close.** All the checks, a reading of the CHANGELOG as a whole, and, when the pull request is ready to merge,
  the move of this folder to `docs/tasks/done/` with its links updated.

## Not in this step

- **A release.** The generated code asks for the version of `constructo-runtime` that generated it, and the crate is
  still numbered 0.2.1, which has no validator. The number has to go up when the next release is made, and these
  changes break enough to make it 0.3.0.
- **The limits recorded on the way:** memory, which has
  [a task](../../todo/2026-12-12-limiting-memory-growth/limiting-memory-growth.md), and translating clauses to Rust,
  which decision 70 leaves open.
