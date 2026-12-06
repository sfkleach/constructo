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
   and report `Type Date has no default value`.
4. **Convert.** `json-exact`, `xml` and `json-typed`, in both directions, with
   round-trip tests.
5. **Codegen.** Read and write the four types, whose `DefaultValue` impls only
   give an error. Add cases to `tests/codegen-harness/`.
6. **Query.** Literals, patterns and comparison first, then the parts, then the
   arithmetic and the differences. The query language has its own lexer and
   parser, so the literals have to be added there too.
7. **Cargo features** for conversion to and from chrono, time and jiff. Test
   each feature alone and all together, and run `just audit`.
8. **Documentation.** The three grammar sources in `syntax/` (then
   `just grammar-md`), the specs for checking, converting, querying and code
   generation, decision records, and `CHANGELOG.md` with the two breaking
   changes under their own heading.
9. **Release.** Set 0.2.0 in both `Cargo.toml` files, including the pin on the
   runtime.

## After the release

Rewrite lesson 04 to use the built-in `Date` in place of its own
`enum Date`. The lesson is expected to be broken until then.
