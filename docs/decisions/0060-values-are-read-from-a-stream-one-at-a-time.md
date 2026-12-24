# 0060 - Values are read from a stream one at a time, 2026-12-02

## Issue

Every way of reading values in `constructo-runtime` took the whole text as a `&str`, which assumes that the input
ends. A program reading a pipe or a connection that stays open could not handle a value until the writer had finished,
and for a stream that never ends, never. Lesson 02a of the tutorial reads such a stream, a value of type `Bool?` a
second from a script, and was written against an API that did not exist. The task is
`docs/tasks/done/2026-11-28-stream-values/`, with its plan.

This is a **Leap**. The API was set out by the task and the lesson, and the one real question, how to find the end of
a value without an incremental parser, had one simple answer.

## Factors

- A value must be handed back as soon as its `;` has arrived. Reading anything after the `;`, even to fill a
  lookahead, would block on a pipe whose writer has nothing more to say yet.
- The lexer and the parser work on a whole text. Making them incremental would touch the code that `check` relies on,
  and would be a large change for one reader.
- The `;` that ends a value is the first one outside a string and a comment, and the characters that decide that are
  all ASCII. In UTF-8 a byte below `0x80` is always a whole character, so the end can be found byte by byte, and a
  character split between two reads of the stream needs no care.
- A stream may carry values of different types, as when one value says what the next is, and a program may read one
  value, write a reply, and read the next. So the type is chosen for each value, and the stream must be reachable
  between values.
- There is no portable way for a program to learn how much memory it may use, so there is no basis for a default
  limit on the size of a value.

## Decision

**The reader is the primitive, and the iterator is built on it.** `codec::Reader<R: BufRead>` has `read`, which gives
the next `Value` or `None` at the end, `into_inner`, which gives the stream back just after the last `;` read, and an
`Iterator` impl. The generated codec has `Codec::reader`, whose `Reader` has `read::<T>`, which names the type of each
value, `values::<T>`, an iterator that borrows the reader, and `into_inner`.

**Frame, then parse.** The reader finds the end of the next value with a small state machine over the bytes, which
knows strings, escapes and `//` comments, and consumes from the stream only up to and including the `;`. It then
parses the text of that one value with the parser that reads a whole text, from the line and column where the value
began, through `lexer::lex_from` and `parser::parse_stream_value`. A string ends at a newline in the framer as it does
in the lexer, so a string that is not closed does not swallow the values on the lines after it.

**An error in a value does not stop the reader.** Since the framer has found where a bad value ends, the next `read`
carries on with the value after it, whether the error was of syntax, of UTF-8 or, in the typed reader, of type. A
server can reject one bad message and keep the connection. An error in reading the stream is fatal, and every later
`read` returns it again rather than a `None` that would look like a clean end. The iterators stop after the first
error, and a caller that wants to carry on uses `read`.

**The limit on the size of a value is optional, with no default.** `set_max_value_bytes(Option<usize>)` sets it, and
it is `None` until the program sets it. Any fixed default would be wrong somewhere, from an embedded board to a machine
with terabytes of memory, and without an API for memory pressure there is no basis for choosing one. The program knows
its environment and its messages, so the number, which is still a guess, is its to make. A value over the limit is a
fatal error, since the framer has not found its end.

## Consequences

- Reading the values of a text one at a time gives exactly what `codec::parse` gives for the whole text: the same
  values, at the same positions, and the same first error. A unit test holds the two together over many texts, read
  through buffers as small as one byte.
- In a string that is not closed, a `;` later on the same line is inside the string, for the lexer too, so the bad
  value runs on to the next `;` after the line and takes the value there with it.
- `Reader` is a name that the generated code adds, so a type of the declarations called `Reader` is renamed, with a
  warning, as `Codec` is.
- The typed `values` returns a boxed iterator, so that the generated code compiles with Rust before 1.82: one
  allocation per iterator, not per value. Since the `where` clauses of
  [decision 70](0070-generated-code-validates-with-the-evaluator-of-check.md), `constructo-runtime` declares that it
  needs Rust 1.82, so the box is no longer needed for that and could be replaced.
- A program that reads untrusted input and sets no limit can be made to use memory without limit. That is documented
  on `set_max_value_bytes`, and is the cost of not guessing.
- `check`, `query` and `convert` still read a values file whole. Moving them to the reader is follow-on work, and
  changes the demonstration in lesson 02a, where `constructo check --stdin` on a stream that never ends prints nothing.
- The additions break nothing, so they come in a patch version, 0.1.3.
