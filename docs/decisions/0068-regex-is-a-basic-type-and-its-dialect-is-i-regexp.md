# 0068 - `Regex` is a basic type and its dialect is I-Regexp, 2026-12-22

## Issue

**Fork.** A `where` clause needs to say what shape a string has, as in a colour being written `#1f2e3d`, and so does a
query. That takes regular expressions: a way to write them in a file, a dialect, and an engine that matches them. The
record was written after the work was done. The details are those of decisions 10 to 14 of
`docs/tasks/done/2026-12-03-where-clause/where-clause.md`.

## Factors

- **A file must mean one thing everywhere.** A schema is read by `constructo`, by the code that it generates and
  perhaps by other implementations, which must agree on which patterns are valid and what they match.
- **A mistake in a pattern should be found where it is written,** as a mistake in a date is.
- **Matching runs on data that the author of the pattern has not seen,** so its time must not grow exponentially.
- **A pattern is full of backslashes,** and doubling each one in a string is a common source of mistakes.
- **`constructo-runtime` had no dependencies,** which [decision 65](0065-the-runtime-has-its-own-date-and-time-types.md)
  gave as a factor.

## Decision

- **The dialect is I-Regexp,** [RFC 9485](https://www.rfc-editor.org/rfc/rfc9485.txt), a subset that the common
  engines agree on. It has no back-references and no look-around, and nor anchors.
- **`Regex` is a basic type,** written `Regex@"…"`, or `⫽…⫽`, which is raw. It is checked and compiled when it is
  read, so a match cannot fail for a fault in the pattern. It has no default.
- **Raw strings are Rust's,** `r"…"` and `r#"…"#` with any number of `#`, so that the escapes of a regex are not
  doubled. They are not for regexes alone: a plain string and the literal of any basic type may be raw, in values, types
  files and queries. See [Strings](../specs/type-checking.md#strings).
- **The operator is `=~` and it always says how much has to match:** `full`, `substring`, `prefix` or `suffix`. The
  dialect has no anchors, and a whole-string match is too surprising a thing to assume. The four words are not
  reserved, and may be changed after trials with users.
- **The engine is the `regex` crate,** which matches in time that is linear in the text. Our own parser checks the
  pattern against the grammar of the RFC and writes the crate's syntax from it, so that the crate's dialect is never
  accepted by accident.
- **It is a plain dependency of `constructo-runtime`,** not a Cargo feature, so that every build accepts the same files
  and a generated program can check every condition that its schema states.
- **A regex is written out as `Regex@r"…"`,** with escapes only where a raw string cannot hold the pattern.

### Limits

- A compiled pattern is limited to the crate's default of 10 MiB. An estimate of our own, from the parse tree, could not
  have guaranteed that a pattern compiles. It bounds repetition, since the engine copies what a count repeats.
- Groups are nested no more than 50 deep, and not the 200 of other nesting, because the crate compiles recursively and
  about 100 groups overflow the stack of a thread in a debug build.

## Consequences

- A program that uses generated code now builds `regex` and the crates that it needs, whether or not its schema has a
  pattern.
- `Regex` is a reserved name, so a schema that declares one of its own has to rename it.
- Some patterns that users know from other tools, such as `^…$`, `\d` and `(?i)`, are not I-Regexp. `^` and `$` are
  ordinary characters in it, so `^a$` is accepted and matches those three characters.
- What is valid depends on the size of the compiled pattern, which is the crate's to decide, so an implementation on
  another engine may draw that line elsewhere.
- `⫽` is not on most keyboards, so `Regex@"…"` is the form that can always be typed.

## Options and Outcome

1. **I-Regexp, checked by us and matched by the `regex` crate. Chosen.**
2. The dialect of the `regex` crate.
3. An engine of our own.
4. A Cargo feature for regexes.

## Pros and Cons of Options

### Option 1: I-Regexp on the `regex` crate

- Pros: a published standard that other implementations can follow, and a mature linear-time engine.
- Cons: a parser and a translation to maintain, and a smaller dialect than users may expect.

### Option 2: the dialect of the `regex` crate

- Pros: nothing to translate, and more features.
- Cons: the format would be defined by one library of one language, and could change with its versions.

### Option 3: an engine of our own

- Pros: no dependency, and I-Regexp is small enough to make it possible.
- Cons: a great deal of work to be fast and correct, above all with the categories of Unicode.

### Option 4: a Cargo feature

- Pros: a program with no patterns builds nothing extra.
- Cons: two builds would accept different files, and generated checks might not compile.
