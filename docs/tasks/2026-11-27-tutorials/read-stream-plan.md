# Plan: release 0.1.3, reading values one at a time from a stream

## Why

Lesson 02a (`docs/teach/02a-reading-from-streams/`) reads a never-ending
stream of `Bool?` values from a pipe. Today every reader in
`constructo-runtime` takes the whole text as a `&str`, which assumes that the
input ends. That assumption is the design blunder the lesson is about. The two
example programs in the lesson are written against an API that does not exist
yet. This release adds it.

The work is the task in
[docs/tasks/todo/2026-11-28-stream-values/](../todo/2026-11-28-stream-values/stream-values.md),
whose Goal section sets out the API. Move it up to `docs/tasks/` when work on
it starts.

## Scope

In 0.1.3:

1. A `Reader<R: BufRead>` in `constructo-runtime`, with `read`, `into_inner`
   and an `Iterator` impl.
2. A typed reader in the generated Rust codec, with `read::<T>`, `values::<T>`
   and `into_inner`.
3. An untyped accessor `as_option()` on `Value`, described below.
4. Lesson 02a finished against the released crate.

Not in 0.1.3, as follow-on work under the same task:

- Moving `check`, `query` and `convert` over to the reader. Lesson 02a uses
  `./emit-bools.sh | constructo check --stdin` printing nothing as its
  demonstration of the problem. When `check` streams, that demonstration
  stops working and the lesson must change with it. Doing the tool in a
  separate release keeps this release small and the lesson stable.
- An asynchronous reader.

## The API

As in the task, with one change from the draft there: the typed `values`
borrows the reader rather than consuming it, so the stream is still reachable
afterwards.

```rust
// constructo-runtime, in `codec`.
pub struct Reader<R> { ... }

impl<R: BufRead> Reader<R> {
    pub fn new(inner: R) -> Reader<R>;
    pub fn read(&mut self) -> Result<Option<Value>, Error>;
    pub fn into_inner(self) -> R;
}

impl<R: BufRead> Iterator for Reader<R> {
    type Item = Result<Value, Error>;
}
```

```rust
// Generated, in the root module next to `Codec`.
impl Codec {
    pub fn reader<R: BufRead>(&self, inner: R) -> Reader<'_, R>;
}

impl<R: BufRead> Reader<'_, R> {
    pub fn read<T>(&mut self) -> Result<Option<T>, Error> where Codec: ReadValue<T>;
    pub fn values<T>(&mut self) -> impl Iterator<Item = Result<T, Error>> + '_ where Codec: ReadValue<T>;
    pub fn into_inner(self) -> R;
}
```

The generated reader applies the codec's settings (`max_depth`, `widening`,
`names`) exactly as `read` does.

`Reader` becomes a name that the generated root module declares, so it joins
`Codec`, `ReadValue`, `WriteValue` and `DefaultValue` in `FIXED` in
`src/codegen/rust/names.rs`. Then a user's own type called `Reader` is renamed
with a warning, as one called `Codec` is today, rather than clashing. Add a
codegen test with such a type.

## How to build it: frame, then parse

Do not make the lexer and parser incremental. Split the work in two:

1. **Framing** finds the end of the next value in the byte stream.
2. **Parsing** runs the existing lexer and parser over that one value's text,
   starting from the line and column where the value began.

Framing is simple because the characters that matter are all ASCII:

| State     | Byte          | Next state                       |
|-----------|---------------|----------------------------------|
| Normal    | `;`           | The value is complete            |
| Normal    | `"`           | String                           |
| Normal    | `/` then `/`  | Comment                          |
| String    | `\`           | Escape (the next byte is taken)  |
| String    | `"`           | Normal                           |
| String    | `\n`          | Normal                           |
| Comment   | `\n`          | Normal                           |

A newline ends a string, as it does in the lexer, where a string cannot span
lines and a newline in one is `Unterminated string` (`scan_string` in
`lexer.rs`). The value is bad either way, and its first error is the same, but
without this rule the framer would carry on in the string, past every `;`,
until a later `"` happened to close it, and so swallow the good values after a
bad one. An escaped newline, `\` and then `\n`, is an error in the lexer too,
so the framer takes the `\n` as the end of the string rather than as the
escaped byte.

In UTF-8 a byte below 0x80 is always a whole character, never part of a longer
one. So the framer can work on bytes, and a character split across two reads
of the buffer needs no special handling. The value's bytes are decoded with
`String::from_utf8` once it is complete. Invalid UTF-8 is an error at the
position of the bad byte.

This meets the requirements of the task as follows:

- **No read-ahead.** The framer uses `fill_buf` and `consume`s only up to and
  including the `;`. Whatever follows stays in the `BufRead` for the next
  `read`, or for the caller after `into_inner`. Nothing waits for input after
  the `;`.
- **Positions.** The reader keeps the line and column at which the next value
  starts. The lexer needs a way to start at a given position: add
  `lex_from(text, start: Pos)` and a matching parser entry point, and keep
  `lex` as `lex_from(text, Pos { line: 1, col: 1 })`. The lexer counts a
  column per character, so the framer counts every byte that is not a UTF-8
  continuation byte (`0x80` to `0xBF`), and a multi-byte character is one
  column, as it is in `check`.
- **Byte-order mark.** Strip it only on the first read.
- **End of input.** A chunk that holds only white space and comments at the
  end of input is `Ok(None)`. Any other chunk at the end of input is the final
  value, which needs no `;`.
- **Agreement with `parse`.** An empty value between two `;`, as in `a;;b`, is
  `Expected value`, as `check` reports it today. Reading the values of a text
  one at a time must give exactly what `parse` gives for the whole text: the
  same values and the same first error at the same position.
- **A size limit, which is optional.** The reader has
  `set_max_value_bytes(Option<usize>)`, so that a program can stop a value
  that never ends from using unbounded memory. The framer checks it as it
  collects bytes. The generated reader passes the same setting through. There
  is no default: a fixed number is wrong somewhere, from an embedded board to a
  machine with terabytes, and without an API for memory pressure there is no
  basis for choosing one. So it is `None` until the program sets it, and
  nothing is added to `limits.rs`. Decision 60 records why.

### Errors

Framing finds a value's end without parsing it, so a reader can carry on past
a bad value: it has already been told where the next one starts. That suits a
server, which can reject one bad message and keep the connection open.

- `read` after an error in a value, whether a syntax error or a type error in
  the typed reader, carries on with the next value. Whether to stop is the
  caller's choice.
- Invalid UTF-8 in a value is an error in that value, and `read` carries on
  with the next one, since the framer has found its end.
- An I/O error or the size limit is fatal. After one, `read` returns the same
  kind of error again rather than `Ok(None)`, which would look like a clean
  end.
- The iterators stop after the first error, as the task says and as `convert`
  does for lines. A caller that wants to carry on uses `read`.

An unterminated string does not swallow the values after it, because a newline
ends the string in the framer as in the lexer. Only a `;` later on the same
line is taken into the bad value.

## Tests

In `constructo-runtime`:

- **Equivalence.** For a table of texts, both valid and invalid, reading one
  value at a time gives what `parse` gives. Run each text through a
  `BufReader` with a capacity of 1 byte as well as the default. A capacity of
  1 forces every token, every string and every multi-byte character across a
  buffer boundary.
- **Framing cases.** A `;` in a string, in a comment and after an escaped
  quote; an unterminated string followed by a newline and a good value, which
  must still be read; a `//` comment at the end of input without a newline; a final value
  without a `;`; empty input; input with only comments; a BOM at the start,
  and a U+FEFF character later in the input, which must not be stripped.
- **No read-ahead.** Use a `Read` that serves `Some(true);` and then panics if
  it is read again. `read` must return the value without panicking.
- **Positions.** An error in the third value reports the line of the whole
  input, for both the untyped and the typed reader.
- **Recovery.** `read` after a bad value returns the next good one. The
  iterator stops after the first error.
- **`into_inner`.** After reading two values, the rest of the input is still
  in the stream.
- **Size limit.** With a limit set, a value over it is an error, and the
  framer stops collecting at the limit, so memory use stays bounded. A value
  of exactly the limit is read. Without a limit, a large value is read.

For the generated code, add the reader to the codegen harness
(`tests/codegen-harness/`): read mixed types from one stream with `read::<T>`,
and read a stream with `values::<T>`.

## Decisions to record

- **0060: values are read from a stream one at a time.** The reader is the
  primitive and the iterator is built on top. Frame, then parse. Errors within
  a value can be recovered from. The size limit is optional, with no default,
  since there is no basis for choosing one.
- **0061: a value has an accessor for an `Option`, `as_option()`.**

## An untyped accessor for `Option`

`as_answer` in the untyped program of lesson 02a matches on `ValueKind` by
hand, which is the clumsiest part of the lesson. Add to `Value`, beside the
accessors of decisions 58 and 59:

```rust
/// An `Option`: `Ok(None)` for `None` or `null`, `Ok(Some(x))` for `Some(x)`.
pub fn as_option(&self) -> Result<Option<&Value>, codec::Error>
```

- It accepts `None` and `null`, and their full names
  `constructo.prelude::None` and `constructo.prelude::null`, on the same
  reasoning that gave `as_bool()` its prelude names (decision 58).
- It accepts `Some` and `constructo.prelude::Some` with a tuple of exactly one
  argument without a name. A postfix `?`, as in `0?`, is already turned into
  `Some(0)` by the parser, so it needs nothing more.
- Anything else is `Expected Option but found ...`, made with
  `codec::expected`, as the other accessors make their errors.
- It is an addition and breaks nothing, so it comes in this patch version.

Unit tests in `ast.rs` cover each accepted spelling, `Some` with no argument,
with two and with a named one, and a value that is not tagged at all.

`as_answer` in the lesson then becomes:

```rust
value.as_option()?.map(Value::as_bool).transpose()
```

and the untyped section of the lesson loses its paragraph on `ValueKind`.

## Release steps

1. Make a feature branch from `main`. This plan and the stream-values task are
   only on `add/teach-folder` so far, so bring both across, then move the task
   to `docs/tasks/`.
2. Implement the runtime reader, then the generated reader, with the tests
   above. `just test` must pass.
3. Write decisions 60 and 61.
4. Bump both crates to 0.1.3: `version` in `Cargo.toml` and in
   `constructo-runtime/Cargo.toml`, and the `=0.1.3` pin on the runtime in
   `Cargo.toml`. `just shippable` refuses a release where the two differ.
5. Add a `v0.1.3` entry to `CHANGELOG.md`, under Added: `Reader` in the
   runtime, the generated `reader()`, the optional `set_max_value_bytes`,
   and `as_option()` on `Value`.
6. Open the PR. After the review is answered, move the task to
   `docs/tasks/done/` as the last commit, and merge.
7. On `main`: `just draft-release v0.1.3`, check the draft release, then
   `just publish-release v0.1.3`.

## Finishing lesson 02a, after the release

1. In `typed/`, regenerate `src/answers.rs` with the released `constructo`,
   build, and run every command quoted in the lesson and the two project
   READMEs. Do the same in `untyped/`. Commit each project's `Cargo.lock`, as
   lesson 02 does.
2. Rewrite `as_answer` in `untyped/src/main.rs` with `as_option()`, and the
   untyped section of the lesson README to match, without its paragraph on
   `ValueKind` and the imports of `TaggedBody` and `ValueKind`. Run the
   untyped commands again, since the error for a bad value may change.
3. Fix the first part of the lesson README:
   - The list of values says `None`, `Some(False)`, `Some(True)`, but the
     emitter writes `null`, `Some(false)` and `Some(true)`.
   - The link to `emit.sh` should be to `emit-bools.sh`.
4. Link lesson 02's "Where to go next" to lesson 02a, in place of the
   sentence about reading values lazily.
5. Ignore `target/` in the lesson projects, since `.gitignore` does not cover
   them, so that following a lesson in place leaves the tree clean.
