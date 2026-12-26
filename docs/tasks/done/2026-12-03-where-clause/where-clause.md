# Task: Pre-conditions on constructor arguments

## Objective

To be able to restrict the range of values accepted by a constructor, so
we can easily express common restrictions such as ranges, one field
preceding another, and so on. This is equivalent to being able to specify
the pre-conditions on the arguments.

Please note that all vision statements are provisional and represent an initial
attempt to visualise the completed feature but made at the point of maximum
ignorance. They should not be regarded as a final specification but a good faith
attempt to capture intent and design. The [decisions](#decisions) below were
made in a review of the vision and take precedence over it.

## Motivation and Vision

Constructo data-types are intended to fulfil the same function for data-values
as a JSON schema fulfils for JSON documents. I am satisfied that enums properly
capture structure but JSON schemas often include useful constraints such as
ordering or string patterns.

I am thinking of the `where QUERY` clause being attached to the constructors of
variants, with the QUERY syntax being drawn from the query language we have
already developed.

```
enum Foo =
  Bar(x: Nat, y: Nat, hex: String)
  where x < y && hex =~ full ⫽#([0-9a-fA-F]{3}){1,2}⫽;
```

Side-conditions can be composed with the same operators as Rust uses, which
is an ugly choice but alignment with Rust is a design principle (although
balanced by the minimisation of overloading principle.) However, in a concession
to readability, we also allow Pythonic equivalents:

- short-circuit conjunction: `&&` and `and`
- short-circuit disjunction: `||` and `or`
- negation: `!` and `not(...)`, where `not` is a function and not a prefix operator
- exclusive-or: `!=`

N.B. The boolean operators `^`, `&` and `|` are not included as they are too
easily confusible with the bitwise-operators from C/C++. [We strive to minimise
operator overloading and consider Rust's decision to repurpose the bitwise
operators a rare questionable design choice.]

Comparisons use the Rust/C/C++/C# set: `==`, `!=`, `<`, `<=`, `>`, `>=`.

Membership uses the `in` operator, borrowed from Python, and its negation is
`not(x in xs)`. The alternative `.contains()` should be equivalent.

Ranges use Rust's syntax, `a..b` and `a..=b`, which replaces `range()`.

See the worked example [here](schema-as-types.md) for a more elaborate version
showing these features working together.

### Regexp Literals and Operators

Regexp literals use the `⫽` as a quote character, and are raw: a backslash is
kept as written. Equivalently `Regex@"..."` using the extended literal syntax,
or `Regex@r"..."` for the raw form. It uses i-regexp syntax between the quotes.

Because the i-regexp syntax does not include leading/trailing anchors (`^`/`$`)
we have a set of regexp operators:

- `=~ full REGEXP` for whole string match
- `=~ substring REGEXP` for substring match
- `=~ prefix REGEXP` for prefix match
- `=~ suffix REGEXP` for suffix match

A bare `=~ REGEXP`, with no adverb, is an error.

## Decisions

These were settled in a review of the vision on 2026-12-17 and 2026-12-18.

**The principle for errors.** Report at least one error with a true, reasonable,
comprehensible message. Other messages are optional. Reporting every error is
not a goal, since it leads to odd semantics for combining errors and to
cascades of messages from a single mistake.

### Meaning and enforcement

1. **Types impose constraints; they do not add details.** A `where` only
   narrows the values a constructor accepts.
2. **Validation is part of the runtime.** The only reason not to validate is
   performance, and that is handled by the codegen flag in 21.
3. **The generated Rust keeps public fields.** It gains a
   `validate(&self) -> Result<(), Violation>` method, which the generated
   readers call. A program calls it itself for the values that it builds.

### What a `where` can see and say

4. **Names.** The fields of the constructor are bare names. `self` is the
   whole value, and `self.0`, `self.1` and so on are the positional
   parameters. Fields and consts share one namespace, with the usual scoping
   of other languages. A `where` sees only the value it constrains: it cannot
   reach other values in the document. Constraints across a document are left
   to the [JSON Schema gap analysis](../../todo/2026-12-17-json-schema-gap-analysis/json-schema-gap-analysis.md).
5. **The language is the query language,** without `#values`. Iterators,
   adaptors and `walk_match` are allowed. A `where` is type-checked when its
   types file is read: it must be a `Bool`, and the types of the fields are
   known. Any error while evaluating it, such as division by zero or an index
   out of range, is a validation error.
6. **There is one language.** Every addition below goes into the query
   language too, so [decision 44](../../../decisions/0044-queries-are-rust-like-expressions-over-a-stream-of-values.md)
   must be updated. The additions are:
   - The ranges `a..b` and `a..=b`, which replace `range()`.
   - The aliases `and` and `or`.
   - The function `not(...)`.
   - The operator `in`.
   - `=~` with its adverbs.
   - `Regex` literals and raw strings.

### Operators

7. **`not` is a function, `not(e)`, and not a prefix operator.** It means
   `!(e)`. So `not a == b` does not parse, and `not(a) == b` and
   `not(a == b)` show their meaning on the page. `!` keeps Rust's precedence.
   A field named `not` can still be read as a bare name, but `not(...)` is
   always the built-in. There is no `not in`: write `not(x in xs)`.
8. **`in` is a comparison.** It has the comparisons' precedence and does not
   chain, so `a in xs in ys` is an error, as `a < b < c` is.
9. **The right side of `in` is an array or a range.**
   - **An array:** membership is by value, as `==` compares.
   - **A range:** `in` works for anything that `<` works on, which is
     numbers, strings, and dates and times, including `Float`, whose ranges
     cannot be iterated. On a range, `in` is two comparisons and builds
     nothing.
   - **A string is refused.** `in` is not a substring test; use
     `s.contains(t)` or `=~ substring`.
   - **Anything else is a type error** when the types file is read:
     `in needs an array or a range on its right, and was given a String`.

   `xs.contains(x)` means `x in xs` for arrays and ranges, and
   `s.contains(t)` is a substring test on strings, as in Rust.
10. **`=~` always takes an adverb:** `full`, `substring`, `prefix` or
    `suffix`. A bare `=~` is an error, since a whole-string match is too
    often assumed when it is not what happens. The adverbs are contextual
    words after `=~`, and are not reserved anywhere else.
11. **The operands of `=~`.**
    - **The left side is a `String` only.** There is no implicit conversion
      to text.
    - **The right side is any expression of type `Regex`:** a literal, a
      const, or a field.
    - **A `String` on the right is a type error:** `=~ needs a Regex on its
      right, and was given a String; write Regex@"…" or ⫽…⫽`.
    - **Matching never compiles an unchecked regex.** Every `Regex` was
      validated when it was read, so `=~` cannot fail with a syntax error in
      the pattern. Each distinct regex is compiled once and cached.

### Literals

12. **`Regex` is a basic type,** usable in types files and values files,
    written `Regex@"…"`, and checked as I-Regexp when it is read. It has no
    default, like `Date`; an optional pattern is `Regex?`. `Regex` is both the
    tag and the name of the type, in line with the other basic types, which
    are whole words.
13. **Raw strings use Rust's syntax:** `r"…"`, `r#"…"#`, `r##"…"##` and so on,
    for every basic type's literal and for plain strings. A backslash in a
    raw string is kept as written, so a regex escape is not doubled:
    `Regex@r"\p{Ll}[\p{Ll}\p{Nd}_]*"`. The hashes let a raw string contain
    `"`.
14. **`⫽…⫽` stays as the raw short form of a `Regex`.** It cannot easily be
    typed on most keyboards, but an editor mode can rewrite `//…//` into
    `⫽…⫽` when the second `//` is typed, with undo for a misfire. Backticks
    were rejected, since Constructo is documented in Markdown, where code is
    quoted in backticks. A regex that contains `⫽` is written with
    `Regex@r"…"`.

### Where a `where` goes

15. **A `where` belongs to the constructor it follows.** Its expression ends
    at the next top-level `,` or `;`, so a `match` inside it is fine.
    - **There is no `where` for a whole enum.** A shared constraint is
      repeated, or written once as a const.
    - **A constructor with no body cannot have a `where`:**
      `Constructor Point has no fields or parameters for a where to constrain`.
    - **Untagged record types and array types have no `where`,** since they
      are written inline. To constrain one, wrap it in a constructor, so
      every constraint has a name for messages and codegen to use.
16. **A `where` on a generic type is checked once, with its type parameters
    unknown,** so it must be good whatever type is chosen. This is the rule
    that generic consts already follow. So `lo < hi` is refused on
    `Range<T>`. Bounds such as `T: Ord` are left to
    [their own task](../../todo/2026-12-17-type-parameter-bounds/type-parameter-bounds.md).
    Checking at each use, as C++ templates do, was rejected: its errors are
    far from their cause, and the generated Rust would need bounds the types
    never declared.

### Defaults and consts

17. **A default is validated when it is computed,** and a default that fails
    its `where` is an error where the argument is left out, as
    `Type T has no default value` is, but naming the `where`. A type that is
    never defaulted is not affected, so `Span(lo: Nat, hi: Nat) where lo < hi`
    is legal although its default is not. The enclosing `where` sees the
    filled-in value. The codec's `DefaultValue` validates in the same way.
18. **A const is validated when its types file is read,** with the error at
    the declaration, by the same check as for a value in a values file. A
    const used inside a `where` is its value, and can be relied on since
    consts are validated first. A const whose validation needs itself, through
    a `where` that uses it, is reported as a cycle at the declaration.

### Order and messages

19. **Nested values are validated inside out.** A value's `where` runs only
    after those of the values inside it have passed, so it can rely on them.
    If an inner `where` fails, the outer one is not evaluated. Siblings are
    independent. `check` may report more than one failure but need not, by
    the principle above. The generated `validate()` stops at the first.
20. **The message names the failing conjunct.** The clause is split on its
    top-level `and` and `&&`, and the first false conjunct is reported with
    its source text, its position in the types file, and the values of the
    names it uses, cut short if long:

    ```
    quiz.values:12:5: Account fails its where clause: password.char_count() >= 12, with password.char_count() = 9
        (types/account.types:6:9)
    ```

    An `or`, a `not(...)` or a `match` is reported whole, not explained
    branch by branch. An error during evaluation reports its conjunct, with
    the evaluator's own message added.

### Tools

21. **`codegen` has `--validate` and `--no-validate`, with `--validate` the
    default.** It decides whether the generated readers call `validate()`.
    It can also be set in the config file. `validate()` is generated in
    either case. There is no per-call bypass such as `read_unchecked()`:
    skipping validation is a decision about the whole program. The header of
    each generated file says whether validation on reading is off.
22. **Which subcommands validate.**
    - **`check`** validates whenever it has types, with exit code 1 for a
      failure. It has no flag to turn validation off.
    - **`convert`** validates too, wherever it reads types. It has no
      `--no-type-check`, since it needs the types to convert, so validation
      cannot be turned off. (Amended on 2026-12-24: this decision first
      supposed such a flag.)
    - **`query`** validates its inputs when it has types, but not its outputs,
      which are new values and often not of any declared type.
    - **`codegen`** validates the consts, since reading a types file does
      that for every subcommand.

### The length of a string

23. **Strings have no `len()`.** They have `char_count()`, which counts code
    points, and `byte_len()`, which counts the bytes of UTF-8. `s.len()` is an
    error that names the two: `Strings have no len(); use char_count() for
    characters or byte_len() for bytes`, reported before evaluation where the
    types are known. Arrays keep `len()`.

    Today `len()` on a string counts bytes, as in Rust. But half of the people
    who write it expect characters, which is what JSON Schema's `minLength`
    and `maxLength`, XSD and Python count, so `password.len() >= 12` would
    silently accept six two-byte characters. As with the adverbs of `=~`, the
    ambiguous form is refused, not given one of its meanings. Removing it
    also makes existing queries fail with a message that names the fix, where
    changing its meaning would alter them silently. Characters are code
    points, not grapheme clusters, since how a string is split into graphemes
    changes between versions of Unicode, and a value should not pass under
    one and fail under the next. Neither name redefines one of Rust's.

## Follow-on work

- Record the design in `docs/decisions/`, and update
  [decision 44](../../../decisions/0044-queries-are-rust-like-expressions-over-a-stream-of-values.md)
  for the additions to the query language and for strings losing `len()`.
- Strings: remove `len()` and add `char_count()` and `byte_len()`, with the error, in the evaluator, both checkers
  and the query spec, plus a CHANGELOG entry, since it breaks queries that use `len()` on a string. The generated
  `validate()` must translate `char_count()` to `chars().count()` and not to `len()`, which needs a test. This
  change stands apart from the `where` clause, and could be done first as a small PR of its own.
- The data syntax: raw strings for plain strings and for every basic type's literal, in values and types files, and
  `⫽…⫽`. `convert` preserves the text of a string, so how it treats a raw string needs deciding.
- `Regex` as a basic type: its marker type for `Literal<K>`, the codecs, codegen, conversion to and from JSON, and
  the I-Regexp check.
- The evaluator: the ranges, `and`, `or`, `not(...)`, `in` and `=~`, in queries and in `where` clauses.
- A regex engine in `constructo-runtime`, probably the `regex` crate, with I-Regexp translated to its syntax first.
  See [i-regexp.md](i-regexp.md).
- The specs: [type-checking](../../../specs/type-checking.md), [query-command](../../../specs/query-command.md),
  [codegen-command](../../../specs/codegen-command.md), [check-command](../../../specs/check-command.md) and
  [convert-command](../../../specs/convert-command.md).
- When [non-finite values](../../todo/2026-11-21-non-finite-values/) arrive, decide what comparisons in a `where` mean
  for them.
