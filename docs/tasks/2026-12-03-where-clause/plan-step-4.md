# Plan for step 4: `Regex` and `=~`

This step adds `Regex` as a basic type, written `Regex@"…"` or `⫽…⫽`, and the query operator `=~` with its four
adverbs. It implements decisions 10 to 12 and 14 of [where-clause.md](where-clause.md). The `where` clause itself is
step 5. The research on the dialect is in [i-regexp.md](i-regexp.md).

## What is already there

- Raw strings, in values, types and queries, including after the `@` of a literal (decision 13).
- The date and time types are a complete precedent for a basic type: a `ValueKind` variant holding the text, a marker
  for `Literal<K>`, the reserved name, the codecs, the conversions, codegen and adoption.
- `regex` is not yet a dependency of either crate, and `constructo-runtime` has no dependencies at all.

## Stages

Each stage is one commit or a few, with its tests, and leaves `just test` passing.

### 4a. The I-Regexp parser and translation

A new module, `constructo-runtime/src/iregexp.rs`, with no dependencies.

- Fetch RFC 9485 and write the parser from Figure 1 itself, not from the outline in i-regexp.md.
- An error gives its character offset in the pattern, and a message.
- Refuse what the grammar allows but has no meaning: `[z-a]` and `a{3,1}`.
- Bound the nesting of groups by `limits::MAX_GROUP_DEPTH`, since the parsers, ours and the crate's, are recursive.
- Write the pattern for the `regex` crate while parsing, so that no tree is kept, as i-regexp.md describes: `.` as `[^\n\r]`, `^`, `$`,
  `&` and `~` escaped where they are literals. The anchors depend on the adverb and are added by the caller:

| Adverb      | Pattern for the crate |
| ----------- | --------------------- |
| `full`      | `\A(?:p)\z`           |
| `prefix`    | `\A(?:p)`             |
| `suffix`    | `(?:p)\z`             |
| `substring` | `(?:p)`               |

### 4b. The engine

Add `regex` to `constructo-runtime`, with `default-features = false` and only the features that are
needed, among them `unicode-gencat` for `\p{…}`.

The crate compiles a pattern recursively, and in a debug build about 100 groups overflow a 2 MiB thread stack, so
groups are limited to `limits::MAX_GROUP_DEPTH`, 50, and not to the 200 of `MAX_DEPTH`. The crate's `nest_limit` is set
to take everything that our parser does.

Tests that settle what has not been tried:

- the crate accepts the translation of a pattern nested as deeply as ours allows;

- the crate accepts `\&` and `\~` in a class;
- it has every category of the RFC, above all `C` and `Cn`;
- `.` matches a character outside the Basic Multilingual Plane;
- the four anchorings, on a pattern with a top-level `|`.

A type, `constructo_runtime::regex::Regex` (the module name is free to change, since it shadows the crate's), holds
the pattern as written. It is checked and compiled when it is made, with the crate's default size limit, so a pattern
that is too large is an error where it is written. That compiles the `full` anchoring, which is the largest, and each
of the others is compiled once, when first used. This meets "compiled once and cached" in decision 11 without a global
cache. Equality and hashing are of the pattern's text.

### 4c. The basic type

`Regex` follows `Date` in each of these places:

| Place | Change |
| ----- | ------ |
| `ast.rs` | `ValueKind::Regex(Regex)`, and `ValueKind::literal("Regex", …)` |
| `literal.rs` | the marker `kind::Regex`, `Literal::<Regex>::new`, no default |
| `codec.rs`, `values_text.rs` | reading, writing and naming the kind |
| `validate.rs` | `Regex` in `BASIC_TYPES`, so the name is reserved |
| `typecheck.rs`, `resolve.rs` | `Ty::Regex`, the error `Type Regex has no default value` |
| `json.rs`, `typed.rs`, `convert.rs`, `exact.rs`, `typed_back.rs` | `{"regex": "…"}` in exact JSON, a string in typed JSON |
| `xml.rs`, `xml_back.rs` | the element `regex` |
| `codegen/model.rs`, `codegen/rust/` | the Rust type, and `[rust.basic.Regex]` in an adoption file |

`Ty::Temporal(TemporalType)` stays as it is. `Regex` gets its own variant, since a regex has no order and none of the
date methods.

A malformed pattern is an error of the syntax, found by the lexer, as a malformed date is (decision 64). Its position
is in the string where the pattern is written raw, and at the literal otherwise, since escapes move the offsets.

### 4d. `⫽…⫽`

`⫽` is U+2AFD. The text between two of them is a `Regex`, raw, on one line, with no control characters.

- The data lexer, `constructo-runtime/src/lexer.rs`, and the query lexer, `src/query/lexer.rs`, share one scanner.
- The stream reader, `reader.rs`, needs new states, so that a `;`, a `"` or a `//` inside `⫽…⫽` is part of the
  pattern. The character is three bytes, `E2 AB BD`, and may be split between two reads.
- A value is written back as `Regex@…` and never as `⫽…⫽` (see [Settled](#settled)).
- Add conformance cases under `syntax/conformance/`, and update the grammar in `syntax/`.

### 4e. `=~` in queries

- Lexer: `=~` as punctuation.
- The words `full`, `substring`, `prefix` and `suffix` may change after testing with users, so each is a constant,
  defined in one place. The parser, the error that names the four and any other message are built from the constants,
  so that renaming one is a change to its line. The documents and the tests that spell the words out change with it.
- Parser: at the level of the comparisons, not chaining, as `in`. The adverb is a contextual word that must follow,
  and `s =~ r` is an error that names the four. The right side is an additive expression, so `s =~ full full` uses a
  variable or field named `full`.
- `syntax.rs`: a `BinOp` variant holding the adverb, so that every walk of the tree takes it as it is.
- `check.rs` and `typed_check.rs`: a `String` on the left and a `Regex` on the right, with the message of decision 11.
  Constant errors are found before any value is read.
- `eval.rs`: match with the compiled pattern. `==`, `!=` and `in` work on regexes; `<` and ranges are refused.

### 4f. Documents

- A decision record for `Regex` and I-Regexp, and the update to decision 44 for `=~`.
- The specs: type-checking, query-command, convert-command, codegen-command, adopt-file-format, validity-checks.
- CHANGELOG, noting the breaking changes: `Regex` is a reserved name, `ValueKind` has a new variant,
  `ValueKind::literal` gives a `LiteralError`, and `Tok::Temporal` is now `Tok::Fenced`.
- The `constructo-runtime` README, which says what it depends on.

## Settled

- **The size of a compiled pattern** is bounded by the `regex` crate's own limit, 10 MiB by default. It is a fixed
  limit, accepted because an estimate of our own, from the parse tree, could not guarantee that a pattern compiles.
  The limit is on repetition: the engine copies what a count repeats, so `((a{1000}){1000}){1000}` asks for a thousand
  million copies.
- **A pattern is compiled when it is read,** so that `=~` cannot fail.
- **`regex` is a plain dependency of `constructo-runtime`,** not a Cargo feature, so that every build accepts the same
  files and a generated `validate()` always compiles. The runtime has had no dependencies until now, which decision 65
  gives as a factor, so the decision record of 4f says why this one is taken.
- **A `Regex` is written out as `Regex@r"…"`,** with as many `#` as it needs, so that its backslashes are not doubled.
  It is written in the escaped form only where a raw string cannot hold it, as with a newline in the pattern. This
  differs from a plain string, which is written with escapes however it was read.
