# Plan for step 5: the `where` clause

This step lets a constructor in a types file have a `where`, checks the clause when the types file is read, and
validates values against it in `check`, `convert` and `query`. It implements decisions 4, 5, 15 to 20 and 22 of
[where-clause.md](where-clause.md). The generated `validate()` and the `--validate` flags (decisions 3 and 21) are
step 6.

## What is already there

- Everything that a `where` can say, as queries: `in`, ranges, `and`, `or`, `not(...)`, `=~`, `char_count()`,
  `match`, iterators and `walk_match`.
- A typed query knows the declarations (`src/query/types.rs`), resolves defaults, consts and widening, and has an
  evaluator that can be given values.
- **The typed checker is far from complete.** With `enum E = E(x: Nat, s: String, f: Float);`, and no values, each of
  `s < x`, `x + s`, `x < f`, `s && true` and `v.x.len()` is accepted today. Decision 5 needs all of them refused when
  the types file is read, and a `where` known to give a `Bool`.

## Stages

Each stage is one commit or a few, with its tests, and leaves `just test` passing.

### 5a. Type every expression

Make `src/query/typed_check.rs` give a type to every operator, method and branch, and refuse operands that do not fit:
arithmetic, comparisons, the boolean operators, unary operators, casts, conditions, guards and method receivers and
arguments. Numbers stay strict, and literals adapt, as decision 44 says.

It needs a strict mode for type parameters (decision 16). A value of an unknown type `T` supports only what every type
supports, such as `==`. A typed query keeps its present leniency where a type is not known from the values.

### 5b. The syntax

- `where` follows a variant: `Span(lo: Nat, hi: Nat) where lo < hi`. It is not a reserved word.
- The query parser lives in `constructo`, and the types parser in `constructo-runtime`. The expression can hold commas
  that are in no brackets, as in `match v with A => 1, B => 2 endmatch`, so its end cannot be found by counting
  brackets. The types parser is therefore given a function that reads one expression and says where it ended.
- `Variant` keeps the text of the clause and its position.
- A constructor with no body cannot have one, with the message of decision 15.
- Names of constructors and consts in a `where` are resolved in the project of the file that writes it.
- `codegen` refuses a schema that has a `where`, until step 6, so that it never writes a reader that ignores one.
- The types grammar in `syntax/`, and conformance cases.

### 5c. Checking the clause

When a types file is read, each `where` is checked with the fields as bare names and `self` as the whole value. It must
be a `Bool`, and `#values` is refused.

### 5d. Validating values

- A walk of a checked value that validates inside out (decision 19), with defaults, consts and widening applied first.
- The clause is split at its top-level `and` and `&&`. The first conjunct that is false is reported as decision 20
  says, with its source text, so the parser keeps where each conjunct starts and ends.
- `check` validates, with exit code 1.

### 5e. Consts and defaults

- A const is validated when its types file is read, and a const whose validation needs itself is a cycle
  (decision 18).
- A default is validated where it is used (decision 17).

### 5f. `convert` and `query`

`convert` validates wherever it reads types. `query` validates its inputs when it has types, and not its outputs.

### 5g. Documents

The specs for type-checking, check-command, convert-command, query-command and validity-checks, the grammar, a
decision record, and the CHANGELOG.

## Settled

- **`convert` has no way to skip validation.** It has no `--no-type-check`, and none is added for `where`.
- **The branches of an `if`, the arms of a `match` and the elements of an array must agree,** and the typed check refuses
  them where they do not, whichever would be used.
- **There is one type checker,** and the fuller checking of 5a applies to queries as well as to `where`, since there is
  one language (decision 6). A typed query with a mistake such as `s < x` is refused before it runs, even where no value
  would have reached the mistake. It can refuse a query that runs today, so the CHANGELOG lists it as a breaking change.

- **The cost of evaluating a `where` is not limited.** `(0..n).iter()`, with `n` taken from a value, can make `check`
  run for hours on a file of one line, and that is accepted. A `walk_match` in a `where` keeps the limit that it has in
  a query, with the default factor of 2.
- **A time budget may be added later.** A limit on the elapsed time of a `where` is arguable, and should be fairly easy
  to add after the fact. A limit in proportion to size is not wanted, since size says little about computation time.

- **A `where` has no memory limit of its own.** `(0..n).iter().collect()` holds about 235 bytes for each element, and
  `n` comes from the data, so a small file can exhaust the store. The answer is one global limit on memory, which is
  [its own task](../../todo/2026-12-12-limiting-memory-growth/limiting-memory-growth.md). Until then this is accepted.
