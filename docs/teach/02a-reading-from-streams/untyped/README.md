# read-bools-untyped: reading a stream without type-definitions

This is the untyped program from [lesson 02a](../README.md). Like the
[typed program](../typed/README.md), it reads values of type `Bool?` from its
standard input and handles each one as soon as it arrives, keeping a running
tally of the answers.

It is _untyped_: there is no types file and no generated code. The reader only
knows Constructo's syntax, so it hands the program a generic `Value` for each
value, and the program has to check that it really is a `Bool?`.

## What is in this folder

- `Cargo.toml`: the project description. Its one dependency is
  `constructo-runtime`, the crate that parses Constructo text.
- `src/main.rs`: the program.

To create a project like this yourself, start with:

```console
$ cargo new read-bools-untyped
$ cd read-bools-untyped
$ cargo add constructo-runtime@0.1.3
```

## How the program works

**The reader.** `Reader::new` takes anything that Rust can read from a buffer,
here the standard input. The reader keeps hold of the input between one value
and the next, and remembers how far it has got, so that an error can say which
line of the whole input it is on.

```rs
let mut input = Reader::new(std::io::stdin().lock());
```

**Reading.** Each call of `read` reads one value:

```rs
while let Some(value) = input.read()? {
    ...
}
```

It hands back a `Value` as soon as its `;` has arrived, and `None` when the
input has ended.

**Checking the shape.** A `Value` could be anything at all, so the function
`as_answer` turns it into an `Option<bool>`, or gives an error. It is one line:

```rs
value.as_option()?.map(Value::as_bool).transpose()
```

The accessor `as_option()` accepts the shapes that an `Option` can have:

- `null` or `None`, which is a tag with nothing after it, gives `None`.
- `Some(...)`, which is a tag and a _tuple_ of exactly one value with no name,
  gives the value inside. Then `as_bool()` checks that it is `true` or `false`.

Anything else is an error, in the same words as `constructo check`.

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

## Things to try

Type a value that is not a `Bool?`:

```console
$ printf 'Some(true);\nnull;\nSome(maybe);\n' | cargo run -q
yes      (yes 1, no 0, unknown 0)
unknown  (yes 1, no 0, unknown 1)
ERROR: Expected Bool but found maybe (<stdin>, line 3, col 6)
```

Compare this with the typed program, which says `Unknown const maybe`. The
untyped reader does not know which consts exist, so `maybe` reads as a name
that might be anything, and only our check of the `Bool` inside rejects it.

Try `Some(true, false);` or `Some { value: true };`. Both are good Constructo
syntax, so the reader accepts them, and it is `as_option()` that rejects them:

```console
$ printf 'Some(true, false);\n' | cargo run -q
ERROR: Constructor Some takes 1 value(s) but has 2 (<stdin>, line 1, col 12)
$ printf 'Some { value: true };\n' | cargo run -q
ERROR: Constructor Some takes a tuple (<stdin>, line 1, col 1)
```
