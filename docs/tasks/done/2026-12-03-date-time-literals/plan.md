# Plan: release 0.2.0, date and time literals

## Scope

Add the four built-in types `Date`, `TimeOfDay`, `DateTime` and `OffsetDateTime`,
and their literals, as decided in
[date-time-literals.md](date-time-literals.md). That document says what the
behaviour is. This one says in what order to build it.

The version is 0.2.0 rather than 0.1.4, because the release breaks existing
code in two ways: the four names become reserved, and `ValueKind` gains four
variants.

## Steps

Each step ends with `just test` passing. Because `ValueKind` is matched
exhaustively, step 2 has to give every match an arm. Where the real behaviour
belongs to a later step, the arm reports an error rather than panicking.

1. **The `temporal` module** in `constructo-runtime`: the four types, with
   parsing, validation, canonical writing, equality and ordering. No
   dependencies. Test the edges: leap years (1900, 2000, 2024), month ends,
   hour 24, second 60, 9 and 10 digit fractions, `-00:00`, years 0000 and 9999.
2. **Syntax.** The lexer, the parser, the four `ValueKind` variants, the four
   accessors and the printer in `values_text`. Add conformance cases under
   `syntax/conformance/`, valid and invalid, with the position of each error.
   Check that `Reader` frames a literal correctly: its text is an ordinary
   string, so the framer should need no change.
3. **Types.** Make the four names basic types, reserved as `Nat` is
   (`validate`, `resolve`, `project`), check values and consts against them,
   and report `Type Date has no default value`. A `TimeOfDay` has midnight as
   its default.
4. **Convert.** `json-exact`, `xml` and `json-typed`, in both directions, with
   round-trip tests.
5. **Codegen.** Read and write the four types. The `DefaultValue` impl of
   `TimeOfDay` gives midnight, and those of the other three only give an
   error. Add cases to `tests/codegen-harness/`.
6. **Query.** Literals, patterns and comparison first, then the parts, then the
   arithmetic and the differences. The query language has its own lexer and
   parser, so the literals have to be added there too.
7. **Documentation.** The three grammar sources in `syntax/` (then
   `just grammar-md`), the specs for checking, converting, querying and code
   generation, decision records, and `CHANGELOG.md` with the two breaking
   changes under their own heading.
8. **Release.** Set 0.2.0 in both `Cargo.toml` files, including the pin on the
   runtime.

The release also carries the adoption of the basic types, which grew out of
step 5 when the conversions to chrono, jiff and time were removed from the
runtime. Its plan is [adopt-basic-types.md](adopt-basic-types.md), and it is
decision 62. And it carries the tutorial lessons so far, from the branch
`add/teach-folder`, whose PR was closed in favour of this one.

All eight steps are done. What remains is the review of the PR.

## After the release

Rewrite lesson 04 to use the built-in `Date` in place of its own
`enum Date`. The lesson is expected to be broken until then.
