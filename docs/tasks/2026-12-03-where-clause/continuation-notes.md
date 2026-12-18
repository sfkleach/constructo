# Continuation notes

Notes for picking this task up on another machine, written on 2026-12-18. Delete this file when the task is done, or
fold anything still useful into the task.

## Where things stand

- The design review is finished. Its outcome is the "Decisions" section of [where-clause.md](where-clause.md),
  numbered 1 to 23, which takes precedence over the vision above it. [schema-as-types.md](schema-as-types.md) is the
  worked example, updated to the decisions. [i-regexp.md](i-regexp.md) is the research on RFC 9485 and needs no
  changes.
- No code has been written. The branch `add/where-clause` has one commit beyond `main`, `cfcb720`, which records the
  decisions and adds two todo tasks:
  [json-schema-gap-analysis](../todo/2026-12-17-json-schema-gap-analysis/json-schema-gap-analysis.md) and
  [type-parameter-bounds](../todo/2026-12-17-type-parameter-bounds/type-parameter-bounds.md).
- The task folder has already been moved out of `docs/tasks/todo/`. It moves to `docs/tasks/done/` as the last commit
  before the merge.

## A suggested order of work

Each step is small enough for a PR of its own, and each leaves the tool working.

1. **Strings lose `len()` (decision 23).** This stands apart from the `where` clause. `len` on strings appears in
   [eval.rs:1473](../../../src/query/eval.rs#L1473), [typed_check.rs:409](../../../src/query/typed_check.rs#L409)
   and [check.rs:200](../../../src/query/check.rs#L200); arrays keep it, at eval.rs:1507. Update the query spec
   (`docs/specs/query-command.md`, line 101), decision 44, and the CHANGELOG, as a breaking change. Nothing in the
   lessons or functional tests calls `len()` on a string.
2. **The query-language additions (decision 6),** without `where` yet: ranges `a..b` and `a..=b` replacing
   `range()`, `and`, `or`, `not(...)`, and `in`. The query lexer and parser are in `src/query/`.
3. **Raw strings (decision 13)** in the data syntax, for plain strings and every basic type's literal. The data lexer
   is `constructo-runtime/src/lexer.rs`. Decide how `convert`, which keeps the text of a string, treats a raw one.
4. **`Regex` as a basic type (decisions 11 to 12, 14):** a marker type for `Literal<K>` in
   `constructo-runtime/src/literal.rs`, following `Date` and the others; the codecs; codegen; `⫽…⫽`; the I-Regexp
   check; the `regex` crate as a new dependency, with I-Regexp translated to its syntax (see i-regexp.md); then `=~`
   with its four adverbs in the query language.
5. **The `where` clause itself:** parsing it in types files, type-checking it when the types are read
   (`src/typecheck.rs` and `src/query/typed_check.rs`), validation in `check`, `convert` and `query` (decision 22),
   defaults and consts (decisions 17 and 18), inside-out order and messages (decisions 19 and 20).
6. **Codegen:** `validate()`, `--validate` and `--no-validate`, the header line, and `DefaultValue` validating
   (decisions 3, 17 and 21). The Rust backend is `src/codegen/rust/`.
7. **Decision records** in `docs/decisions/`, and the specs listed under "Follow-on work" in where-clause.md.

Steps 1 to 3 could go on `main`'s line as separate PRs before this branch, which would keep this branch to the
`where` clause itself. Ask the user before splitting.

## Points that are easy to get wrong

- `not` is a function, not a prefix operator, so `not a == b` must fail to parse.
- `=~` with no adverb is an error, and the adverbs are contextual words, reserved nowhere else.
- In a query file, `//` starts a comment, so `⫽` cannot be replaced by `//` in the language itself.
- `in` on a string is refused; it is not a substring test.
- The default of a type that fails its `where` is an error where the argument is left out, not at the declaration.
- A `where` on a generic type is checked once with its type parameters unknown, so `lo < hi` on `Range<T>` is
  refused.
- `char_count()` in generated Rust is `chars().count()`, never `len()`.
- Errors: one true, comprehensible message is required, and the others are optional. Don't build machinery to collect
  every failure.

## Working with the user

These are kept in Claude's memory on the first machine, which does not travel with the repository:

- When grilling or explaining a design, ask one question at a time, with a recommendation.
- Commit only when asked, and never push: the user pushes. Never force-push, and don't use `git stash`.
- No `Co-Authored-By` trailer in commits, and no "Generated with Claude Code" line in pull requests.
- Draft replies to review threads and edits to PR descriptions, and post them only after the user has seen them.
- Never delete local branches. A branch whose remote has gone means "merged" to the user.
- Housekeeping may be committed on `main`; code and specs go through PRs.
- At the end of a session, list local branches with commits not on the forge, and remind the user to push them.
