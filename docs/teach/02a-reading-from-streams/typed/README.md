# read-bools-typed: reading a stream with type-definitions

This is the typed program from [lesson 02a](../README.md). It reads values of
type `Bool?` from its standard input and handles each one as soon as it
arrives, keeping a running tally of the answers. It never assumes that the
input will end. A pipe from another program may stay open for as long as that
program runs, which may be forever.

## What is in this folder

- `Cargo.toml`: the project description. Its one dependency is
  `constructo-runtime`, which the generated code needs.
- `answers.types`: the type-definitions. `Bool?` comes from the prelude, so
  for now the file declares nothing, but `constructo codegen` still needs it.
- `src/answers.rs`: the code that `constructo codegen` generated from
  `answers.types`. Do not edit it.
- `src/main.rs`: the program.

To create a project like this yourself, start with:

```console
$ cargo new read-bools-typed
$ cd read-bools-typed
$ cargo add constructo-runtime@0.2.0
```

Then write `answers.types` and generate the code from it:

```console
$ constructo codegen --lang=rust answers.types > src/answers.rs
```

## How the program works

**The reader.** The codec's `reader` takes anything that Rust can read from a
buffer, here the standard input, and gives back a reader. The reader keeps
hold of the input between one value and the next, and remembers how far it
has got, so that an error can say which line of the whole input it is on.

```rs
let mut input = codec.reader(std::io::stdin().lock());
```

**Reading.** Each call of `read` reads one value, of the type that we ask for:

```rs
while let Some(answer) = input.read::<Option<bool>>()? {
    ...
}
```

`read` hands back a value as soon as its `;` has arrived, while the program on
the other end of the pipe is still writing. It gives `Some(value)` for a value
and `None` when the input has ended. Compare this with `read` in
[lesson 02](../../02-reading-constructo-files/typed/README.md), which needs
the whole text in a string before it can start.

**The types.** `Bool?` is short for `Option<Bool>`, which the codec turns into
Rust's `Option<bool>`. So `Some(true)` becomes `Some(true)`, and `null`
becomes `None`.

**Errors.** If a value is wrong, the `?` passes the error to `main`, which
prints it and stops. The values before it have already been handled and
printed. There is no way to take that back, and a program that reads a stream
has to be written with that in mind.

## Running it

Pipe the emitter from the lesson folder into the program:

```console
$ ../emit-bools.sh | cargo run -q
yes      (yes 1, no 0, unknown 0)
unknown  (yes 1, no 0, unknown 1)
no       (yes 1, no 1, unknown 1)
...
```

A line appears every second, as each value arrives. Press Ctrl-C to stop both
programs.

A stream that does end is fine too:

```console
$ printf 'Some(true);\nnull;\n' | cargo run -q
yes      (yes 1, no 0, unknown 0)
unknown  (yes 1, no 0, unknown 1)
End of input after 2 answers.
```

## Things to try

Type the values yourself. Run `cargo run -q` on its own, then type
`Some(false);` and press Enter. The answer appears at once. Press Ctrl-D to end
the input.

Type a value that is not a `Bool?`. The program reports the error and stops,
but the answers before it have already been printed. Notice that the line
number counts from the start of the input, not from the start of the value:

```console
$ printf 'Some(true);\nnull;\nSome(maybe);\n' | cargo run -q
yes      (yes 1, no 0, unknown 0)
unknown  (yes 1, no 0, unknown 1)
ERROR: Unknown const maybe (<stdin>, line 3, col 6)
```
