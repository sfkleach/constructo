# Task: Read a values file value-by-value from a stream

## Overview

A values file is a sequence of values separated by semi-colons, which suits
processing one value at a time: a log, a feed of messages, or a pipe from
another program. The library does not do this. Every entry point of
`constructo-runtime` takes the whole text as a `&str`, and a program that has
an `io::Read` must read it all into a `String` first. This came up while
writing lesson 02 of the tutorial, where the example program reads a file with
`std::fs::read_to_string` and then calls `codec::parse_one`.

We want a reader that takes a stream and hands back each value as soon as it
is complete, holding in memory only the value being read.

## What exists today

- **The lexer** (`lexer::lex`) copies the text into a `Vec<char>`, which is
  four bytes a character, and produces the complete `Vec<Token>` before the
  parser starts.
- **The parser** (`parser::parse_values`) works over that token vector and
  returns a `Vec<Value>`. `codec::parse` and `codec::parse_one` wrap it.
- **The generated code** of `constructo codegen --lang rust` follows suit: its
  `read` and its reader of many values take `text: &str`
  (`src/codegen/rust/codec.rs.in`).
- **`constructo query`** is lazy across its inputs, as decision 0044 says
  ("Laziness lets `#values.take(1)` stop reading early"), but not within one.
  `stream_of` in `src/query/mod.rs` parses each input whole into a `Vec<Value>`
  and then iterates over it, so a large file, or the standard input, is held in
  memory before the first value is seen.
- **`constructo convert`** already streams its line-based inputs (`jsonl-exact`
  and `jsonl-typed`), one line at a time, and writes the output for the lines
  before a bad one. A Constructo values file is still parsed whole.

So the principle is established for queries and for lines, but the reader of
values files does not yet support it.

## Goal

The primitive is reading _one_ value from an open stream, and leaving the
stream where it is for whatever reads next. An iterator is then a thin layer on
top. Both are wanted. Lesson 02a of the tutorial
(`docs/teach/02a-reading-from-streams/`) is written against this API, and is
its first caller.

**In `constructo-runtime`**, a reader that wraps a `BufRead`, along the lines
of:

```rust
pub struct Reader<R> { ... }

impl<R: BufRead> Reader<R> {
    pub fn new(inner: R) -> Reader<R>;
    /// The next value, `Ok(None)` at the end of the input.
    pub fn read(&mut self) -> Result<Option<Value>, Error>;
    /// The stream back, positioned just after the last value read.
    pub fn into_inner(self) -> R;
}

impl<R: BufRead> Iterator for Reader<R> {
    type Item = Result<Value, Error>;
}
```

**In the generated codec**, a typed reader on top of it:

```rust
impl Codec {
    pub fn reader<R: BufRead>(&self, inner: R) -> Reader<'_, R>;
}

impl<R: BufRead> Reader<'_, R> {
    /// The next value as a `T`, `Ok(None)` at the end of the input.
    pub fn read<T>(&mut self) -> Result<Option<T>, Error> where Codec: ReadValue<T>;
    /// An iterator of the values, each as a `T`.
    /// Borrows the reader, so that the stream is still there afterwards.
    pub fn values<T>(&mut self) -> impl Iterator<Item = Result<T, Error>> + '_ where Codec: ReadValue<T>;
    pub fn into_inner(self) -> R;
}
```

Why a reader rather than only an iterator:

- **The type is chosen per value.** A protocol may read a header and then a
  body whose type depends on it. An iterator fixes one `T` for the stream.
- **Reading can take turns with writing.** A client or server reads one
  request, writes a reply and reads the next, which needs the stream between
  values, not hidden inside an iterator.
- **It needs a struct, not a free function over `&mut R`.** `BufRead` lets a
  call `consume` only up to the `;`, so the bytes after it stay for the next
  read, and that part could be stateless. But the line and column must carry
  on across calls, and a byte-order mark is stripped only at the start, so
  something must hold that state between values.

The `&str` functions stay, as thin wrappers, since they are the simplest API
for a small file and the existing callers use them.

## Points to settle

- **When a value is complete.** The `;` between values is a separator and the
  last one is optional (see `syntax/dv_grammar_tabatkins.txt`). A value is
  complete only when the next token is a `;` or the end of the input, because
  a tag such as `Follow` could still be followed by `{`, `(` or `[`. So each
  value is handed back when its `;` arrives, and a final unterminated value
  at the end of the input.
- **No blocking read-ahead.** On an interactive pipe, the reader must hand back
  a value as soon as its `;` is read, without waiting for more input. The lexer
  must not read past the `;` to fill a lookahead buffer.
- **Errors after values.** The values before a syntax error have already been
  handed out. This matches what `convert` does for lines. A caller that wants
  all or nothing collects the values first. After an error the iterator ends.
- **Positions.** Lines and columns continue across the stream, so a diagnostic
  points at the right place in the whole input.
- **Text encoding.** Decode UTF-8 incrementally, with a character that spans two
  reads of the buffer handled correctly, and strip a byte-order mark only at
  the very start.
- **Limits.** The depth limit already applies to each value. Consider a limit on
  the size of one value, so that an input with an unending value cannot use
  unbounded memory. Look at `limits.rs` for the existing limits.

## Callers to move over

- `stream_of` in `src/query/mod.rs`, so that `#values.take(1)` stops reading a
  large file or the standard input early.
- `convert` for values-file inputs, so its output streams as it does for lines.
- `check`, which can then check a large values file in constant memory.
- The generated Rust code, which could offer a reader of many values from a
  `BufRead` next to the one from a `&str`.

## Out of scope

- Types files. They are read whole because their definitions refer to each
  other in any order.
- Asynchronous readers (`AsyncRead`). We can add an asynchronous reader later,
  on top of the same incremental lexer.
