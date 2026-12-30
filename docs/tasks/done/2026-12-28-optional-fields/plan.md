# Plan: optional fields and parameters

This implements [the design](optional-fields.md). The tests pass at the end of every step, so each can be a commit.

The order avoids a stage in which everything fails: the marker is read first and does nothing, then the repository's
own files are marked, and only then is it enforced.

| Step | What it does                                                              | Main crate or folder  |
|------|---------------------------------------------------------------------------|-----------------------|
| 1    | [Reads `?:`](#step-1-read-the-marker)                                     | `constructo-runtime`  |
| 2    | [Marks the examples and tests](#step-2-mark-the-examples-and-tests)       | `syntax`, `tests`     |
| 3    | [Enforces it for tuples](#step-3-enforce-it-for-tuples)                   | both                  |
| 4    | [Allows a field to be left out](#step-4-allow-a-field-to-be-left-out)     | both                  |
| 5    | [Checks the defaults](#step-5-check-the-defaults-at-the-declaration)      | `constructo`          |
| 6    | [`convert`](#step-6-convert)                                              | `constructo`          |
| 7    | [The generated code](#step-7-the-generated-code)                          | both                  |
| 8    | [The documentation](#step-8-the-documentation)                            | `docs`                |

## First: a bug in the typed query

This was fixed in [PR 40](https://github.com/sfkleach/constructo/pull/40), before step 1.

A typed query hardly checks the constructors that it uses to build values. With the types
`enum Box = Box { w: Float, h: Float }, Rect(w: Float, h: Float), Pt(Nat, Nat);`, version 0.4.0 accepts each of these
and writes it, although `check` refuses the result:

| In the query             | What is wrong                          |
|--------------------------|----------------------------------------|
| `Box { w: 3.0 }`         | A field is missing.                    |
| `Box { w: 3.0, h: "x" }` | A field has the wrong type.            |
| `Box(1.0, 2.0)`, `Box`   | The constructor takes a record.        |
| `Pt(3)`, `Pt(3, 4, 5)`   | The number of arguments is wrong.      |
| `Pt("a", 4)`             | An argument has the wrong type.        |
| `Rect(1.0, w: 3.0)`      | An argument is given twice.            |

Only an unknown field or parameter, and a field given twice, are reported. The check is the `Ctor` case of
`expr_unrecorded` in [typed_check.rs](../../../../src/query/typed_check.rs).

This is a bug whatever becomes of optional fields, so it is fixed first and apart from this task, by the rules of
0.4.0. A record with a `..base` may leave out fields, since the base supplies them. Steps 3 and 4 then change what that
check requires: a parameter that is not marked must be given, and a field that is marked may be left out.

## Step 1: Read the marker

- **Lexer.** Add the token `?:` to [lexer.rs](../../../../constructo-runtime/src/lexer.rs), before the single
  characters, as `::` is. Nothing that is legal now has a `:` straight after a `?`.
- **AST.** Add `optional: bool` to `Field` and `Parameter` in [ast.rs](../../../../constructo-runtime/src/ast.rs).
- **Parser.** In [parser.rs](../../../../constructo-runtime/src/parser.rs), `tuple_body` and `record_body` accept `?:`
  where they accept `:`. `record_body` also reads bare records, so it is told which of the two it is reading.
- **Errors of the syntax,** each at the marker:
  - on a field of a bare record: `A field of a record type without a constructor cannot be optional`;
  - with nothing before it, as in `P(?: Nat)`: `Only a named parameter can be optional`;
  - written as two tokens, as in `port? : Nat`: `Write ?: with no space in it`.
- **Grammar.** Update `Field` and `NamedParameter` in `syntax/dt_grammar_tabatkins.txt`, and give bare records a rule of
  their own, since they no longer share `RecordBody` with constructors. Then run `just grammar-md`, which needs
  `wkhtmltopdf`.
- **Tests.** Unit tests of the lexer and parser, valid and invalid files in `syntax/examples/types/`, and a case in
  `syntax/conformance/lexer/invalid`, which holds only values files, where the marker is always an error.

## Step 2: Mark the examples and tests

Mark a parameter with `?:` only where a value relies on leaving it out, since the others should be mandatory. No lesson
declares a named parameter, so no lesson changes. The places that matter are:

- `syntax/examples/values/typed/schema.types`, for `valid/omitted-arguments.values`. Two parameters there stay
  mandatory, as step 5 refuses them if they are marked: the `content` of `Cell<T>`, whose type is `T`, and the `chain`
  of `Linked`, whose default is recursive. So `Cells(Cell("x"))` in that file gives its `content`, and the examples in
  `invalid` that leave these two out, `omitted-argument-unknown-type` and `omitted-argument-recursive-default`, are
  removed. Step 5 adds their equivalents as types files that are refused;
- `syntax/examples/convert/typed/schema.types` and `default-explosion.types`;
- the types that `tests/functest.sh` writes for itself, mostly under `omitted arguments`;
- the types in the unit tests of `typecheck.rs`, `typed.rs`, `typed_back.rs`, `lib.rs`, `query/tests.rs`,
  `query/typed_check.rs`, `codegen/` and the runtime's `validate/tests.rs`;
- `syntax/examples/codegen/` and `tests/codegen-harness`.

Step 3's rule was switched on for a while to find them, and every test passed with it on as well as off, so none should
be left for step 3 to find.

## Step 3: Enforce it for tuples

- `bind_arguments` in [typing.rs](../../../../constructo-runtime/src/typing.rs) is the one place where the checker, the
  evaluator and `convert` match arguments to parameters, so the rule goes there. A named parameter that is not given and
  is not optional is an error at the constructor: `Missing argument h in Rect`. An unnamed one is still a count error,
  and is reported first.
- The schema in generated code does not carry the marker until step 7. Until then
  [validate.rs](../../../../constructo-runtime/src/validate.rs) treats every named parameter as optional, as now.
- **Tests.** An optional parameter before, between and after mandatory ones, given by position, by name and not at all;
  the `Range` example of the design, with the optional parameter first; and a missing argument in a const, a
  values file and a query.

## Step 4: Allow a field to be left out

The checker and the evaluator go together, since a `where` clause may read a field that was left out.

- **Checker.** `check_members` in [typecheck.rs](../../../../src/typecheck.rs) accepts a missing field that is optional,
  and notes it in `omitted`, as `check_variant` does for an argument. The messages about defaults say `argument`, and
  must say `field` for a field.
- **Evaluator,** in [eval.rs](../../../../constructo-runtime/src/query/eval.rs). Each of these handles a left-out
  argument already, and needs the same for a field:

  | Function           | What changes                                                                              |
  |--------------------|-------------------------------------------------------------------------------------------|
  | `field`            | Typed, gives the default. Untyped, has the new message, for a constructor only.           |
  | the step of `update` | Adds the field, with its default, before changing it.                                   |
  | `bind_members`     | A pattern can name a left-out field. Typed, one without `..` must mention every field.    |
  | `members`, for `==` | Compares the declared fields, so a left-out field equals its default written out.        |
  | `fits_body`        | Requires the same number of members as fields. It must allow for optional ones.           |
  | `typed_nodes`      | Counts the nodes of the default, for the limit on a walk.                                 |

- **Validation,** in [where_check.rs](../../../../constructo-runtime/src/query/eval/where_check.rs). `members` walks the
  defaults of left-out fields, as `arguments` does, with the note `in the default of a field that C leaves out`.
- **Accessors.** `require_field` of a `Value` has no types, so for a constructor it cannot say whether a missing field
  was left out on purpose. Its message stays, and its documentation says so.
- **Tests.** Each row of the table, typed and untyped, for a constructor with a record and a bare record; and a `where`
  that reads a left-out field.

## Step 5: Check the defaults at the declaration

For each optional field and parameter in each types file, build the default and validate it.

- **When.** Straight after the consts are validated in [lib.rs](../../../../src/lib.rs), since a clause may use a const.
  It is skipped by `--no-type-check`, as the checks of consts and clauses are.
- **How.** `default_nodes` in `typecheck.rs` already says whether a default exists, without building it. If it does,
  `default_value` in [types.rs](../../../../constructo-runtime/src/query/types.rs) builds it, and the validator checks
  it.
- **Errors,** at the field or parameter, starting with `Argument` or `Field`:
  - `Argument when cannot be optional, as type Date has no default value; use Option<Date>`
  - `Argument during cannot be optional, as the default of Span fails its where clause: lo < hi; use Option<Span>`
  - `Argument value cannot be optional, as type T has no default value; use Option<T>`
- **The suggestion** is left out if the file cannot see the prelude's `Option`, as under `--no-prelude`.
- **Type parameters** are left open when the default is built, so a default that needs one is an error here. The message
  `Cannot work out the default value of argument x: its type is not known` can then never be reached at a use, so
  it goes, from `typecheck.rs`, `types.rs` and the type-checking spec.
- **Examples.** Add `x?: T` and a recursive default to `syntax/examples/types/parses-but-invalid`, in place of the
  two that step 2 removed.
- **Unit tests to change.** Step 2 marked some parameters that this step refuses, since the tests are about leaving them
  out: `other?: T` of `Pair` and `v?: T` of `Val`, and `at?: Span` of `W`, in `query/tests.rs`; and in `typecheck.rs`
  `content?: T` of `Box` and `Cell`, and the types with no default or a recursive one. The error moves to the
  declaration, or the test needs a type that does not depend on `T`.
- **Not reported here:** a default that is over `--default-limit`, which is still reported where the part is left out.
- **Tests.** Each type with no default, a recursive enum, a failing clause, a clause that uses a const, `x?: T`,
  `x?: Box<T>` whose default needs a `T`, `x?: [T]` and `x?: Option<T>`, which are fine, a default over the limit, and
  `--no-prelude`.

## Step 6: `convert`

- [typed.rs](../../../../src/typed.rs), which writes `json-typed`, writes the default of a left-out field.
- [typed_back.rs](../../../../src/typed_back.rs), which reads it, accepts a missing key for an optional field, and
  leaves the field out of the value.
- `json-exact` and `xml` write a value as it stands and should need no change. Tests in both directions confirm it.

## Step 7: The generated code

- **Model.** Carry `optional` from the declaration into `Parameter` and `Field` in
  [model.rs](../../../../src/codegen/model.rs).
- **Reading.** `codec::arguments` in [codec.rs](../../../../constructo-runtime/src/codec.rs) takes which parameters are
  optional, and has the new error. A constructor with optional fields needs a form of `codec::fields` that gives
  `None` for one that is missing, and the generated code fills in the default. Bare records keep the present function.
- **Validation.** `Body::Record` and `Body::Tuple` of the schema carry the marker, and the allowance of step 3 goes.
- **The harness.** `omitted-mandatory-argument.values` is `Accepted` in `tests/codegen-harness` until this step, as the
  codec does not refuse it. It becomes `refused!(Cells)`, and `Entry::Accepted` goes. The values of
  `omitted-fields.values`, which are valid, are `refused!` until this step, and become `read!`.
- **No change** to the Rust types, or to writing, which writes every part.
- **Tests.** Generate and compile a type with optional fields in `tests/codegen-harness`, and check that a codec and
  `check` give the same message for each error.

These change the API of `constructo-runtime`, so generated code must be generated again with the new version.

## Step 8: The documentation

- **Decision 72,** with the reasons in the design, including the one for giving named parameters by position. It amends
  decisions 17 and 18, and 56, since only an optional parameter would now have a default in a generated class.
- **Specs:** `type-checking.md` mostly, then `query-command.md`, `convert-command.md`, `codegen-command.md` and
  `adopt-file-format.md`. The example `Pair(1)` in `query-command.md` leaves out an `other: T`, which can no longer be
  optional, so it needs another example.
- **Changelog:** an entry under Breaking changes, for the language and for the API of the runtime.
- **Lessons:** the generated code in them is made again once the new version is released, as for 0.4.0.

## Checks

Before each commit: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo fmt --all --check`, `just functest`, and `cargo doc` with `RUSTDOCFLAGS="-D warnings"`.
