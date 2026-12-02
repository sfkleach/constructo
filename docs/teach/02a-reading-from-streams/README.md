# Lesson 02a: Reading Constructo Values from a Stream

## Overview

In Lesson 02 we learned how to read a single Constructo value from a document.
But documents and streams consist of an indefinite series of values that we 
can consume one-by-one. So this lesson teaches you about reading values one
by one - avoiding the need to load the entire (infinite) stream in one
step.

## The emitter helper script

To demonstrate this, we start with a simple program that creates a stream
of data-values. We can make this quite simple - a list of optional boolean
values. The type is simply `Bool?`, with three values.

- `null`, which is the prelude's name for `None`
- `Some(false)`
- `Some(true)`

Because the emitter is not the focus of this lesson, we have provided a
simple `bash` shell script in [emit-bools.sh](emit-bools.sh). It writes a random
`Some(true)`, `Some(false)` or `null` once a second, one per line with a `;` after
each, and runs until you press Ctrl-C or the reader closes the pipe.

```sh
$ ./emit-bools.sh          # one value per second
$ ./emit-bools.sh 0.1      # ten a second
$ ./emit-bools.sh 0        # as fast as the reader will take them
```

Try it out now in a terminal, so you get what is happening.

## Reading from the stream typed-value by typed-value

### Why lesson 02's way does not work here

In lesson 02 we read the whole file into a string and then parsed it. We could
do the same with the standard input, by reading all of it into a string. But
the emitter never stops, so that string is never finished, and the program
would sit there forever without handling a single value.

You can see this happen with the `constructo` tool, which reads its input in
the same way. Try it:

```console
$ ./emit-bools.sh | constructo check --stdin
```

Nothing is printed, however long you wait, even though a new value arrives
every second. Press Ctrl-C to stop it. What we need instead is a way to read
_one_ value, use it, and then go back for the next.

### Setting up the typed project

In this lesson we build up the program step by step. But you can follow along
in the [complete study project](typed/README.md) as an alternative.

As in lesson 02, we start with the type-definitions and ask `constructo
codegen` to turn them into Rust. Our stream is of the type `Bool?`, which
Rust will see as `Option<bool>`. `Bool` and `Option` come from the prelude, so
we have nothing of our own to declare, and `answers.types` is just a comment:

```
// The stream is of the prelude type `Bool?`, so there is nothing to declare
// yet. The file is still needed, because `constructo codegen` writes the codec
// from it.
```

Then generate the code, as before:

```console
$ constructo codegen --lang=rust answers.types > src/answers.rs
```

The `main` function is almost the same as in lesson 02. There is no file name
to take from the command line, because we read the standard input, so errors
are reported against `<stdin>` instead:

```rs
#[rustfmt::skip]
mod answers;

use constructo_runtime::codec::Error;
use std::process::ExitCode;

fn main() -> ExitCode {
    match read_answers() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Report the error in the same form as `constructo check` does.
            match error.pos() {
                Some(pos) => eprintln!("ERROR: {} (<stdin>, {pos})", error.message()),
                None => eprintln!("ERROR: {} (<stdin>)", error.message()),
            }
            ExitCode::FAILURE
        }
    }
}
```

### Reading one value at a time

In lesson 02 the codec's `read` took a string. This time we ask the codec for
a _reader_ instead, and give it the standard input:

```rs
fn read_answers() -> Result<(), Error> {
    let codec = answers::codec();

    // The reader keeps hold of the standard input, and of where it has got to
    // in it, between one value and the next.
    let mut input = codec.reader(std::io::stdin().lock());

    // TO BE CONTINUED ...
}
```

The `lock()` gives the reader the standard input to itself, which is what lets
it read the input a buffer at a time.

The reader's `read` reads one value, of the type that we ask for. It waits
until the value has arrived, and hands it back as soon as its `;` has been
read, without waiting for anything after it. So it gives back:

- `Ok(Some(answer))` when there is a value,
- `Ok(None)` when the input has ended, which for a pipe means that the program
  writing to it has finished,
- `Err(error)` when the value is wrong.

That fits Rust's `while let` exactly. The `?` passes an error back to `main`,
and the loop stops when the input ends:

```rs
    while let Some(answer) = input.read::<Option<bool>>()? {
        // DO SOMETHING WITH answer ...
    }
```

The `::<Option<bool>>` says which type we want. The reader does not decide it,
so each `read` could ask for a different type. That matters for messages where
one value says what kind of value comes next.

Now we can do something with each answer. Ours is a running tally, which we
print each time, so that we can see that each value is handled as soon as it
arrives. Here is the whole of the function:

```rs
fn read_answers() -> Result<(), Error> {
    let codec = answers::codec();

    // The reader keeps hold of the standard input, and of where it has got to
    // in it, between one value and the next.
    let mut input = codec.reader(std::io::stdin().lock());

    let (mut yes, mut no, mut unknown) = (0, 0, 0);

    // Each `read` waits for the next value and hands it back as soon as its
    // `;` has arrived. It gives `None` when the input has ended.
    while let Some(answer) = input.read::<Option<bool>>()? {
        let word = match answer {
            Some(true) => {
                yes += 1;
                "yes"
            }
            Some(false) => {
                no += 1;
                "no"
            }
            None => {
                unknown += 1;
                "unknown"
            }
        };
        println!("{word:<8} (yes {yes}, no {no}, unknown {unknown})");
    }

    // The input has ended, which for a pipe means that the program writing to
    // it has finished.
    println!("End of input after {} answers.", yes + no + unknown);
    Ok(())
}
```

Because `answer` is an `Option<bool>`, the `match` must cover all three cases,
and the compiler tells us if we forget one.

### Running it

Pipe the emitter into the program:

```console
$ ./emit-bools.sh | (cd typed && cargo run -q)
yes      (yes 1, no 0, unknown 0)
unknown  (yes 1, no 0, unknown 1)
no       (yes 1, no 1, unknown 1)
...
```

This time a line appears every second, as each value arrives. Press Ctrl-C to
stop both programs.

You can also be the emitter yourself. Go into the `typed` folder, run
`cargo run -q` on its own, and type `Some(false);` and Enter. The answer
appears straight away. Press Ctrl-D to end the input, and the program prints
its total.

Now type a value that is not a `Bool?`:

```console
$ printf 'Some(true);\nnull;\nSome(maybe);\n' | cargo run -q
yes      (yes 1, no 0, unknown 0)
unknown  (yes 1, no 0, unknown 1)
ERROR: Unknown const maybe (<stdin>, line 3, col 6)
```

Two things are worth noticing. The answers before the mistake have already
been printed: when we read a stream, we act on each value before we know what
comes after it, and nothing can take that back. And the error is on line 3,
counting from the start of the input. That is why the reader remembers how
far it has got.

### Reading with a `for` loop

A reader can also be turned into an iterator, with `values`, which suits a
`for` loop:

```rs
    for item in codec.reader(std::io::stdin().lock()).values::<Option<bool>>() {
        let answer = item?;
        // DO SOMETHING WITH answer ...
    }
```

Each item is a `Result`, because any value might be wrong, and after an error
the iterator stops. This is handy when every value has the same type and we
want Rust's iterator methods, such as `take(10)` to read just the first ten.
But the iterator has the type fixed and holds on to the reader, so when we
want to choose the type of each value, or to stop and do something else with
the input, `while let` with `read` is the one to use.

To read all the code, take a look at our [example typed solution](typed/README.md).

## Reading from the stream value by value, without types

As in lesson 02, we can do the same without any type-definitions, and without
`constructo codegen`. You can follow along in the
[complete study project](untyped/README.md).

The runtime has its own `Reader`, which we create from the standard input. It
works just like the codec's reader, except that it knows nothing about types,
so its `read` gives back a generic `Value`:

```rs
use constructo_runtime::ast::Value;
use constructo_runtime::codec::{Error, Reader};
```

```rs
fn read_answers() -> Result<(), Error> {
    // The reader keeps hold of the standard input, and of where it has got to
    // in it, between one value and the next.
    let mut input = Reader::new(std::io::stdin().lock());

    while let Some(value) = input.read()? {
        let answer = as_answer(&value)?;
        // DO SOMETHING WITH answer, AS BEFORE ...
    }
    Ok(())
}
```

The `main` function and the tally are exactly the same as in the typed
version.

The new part is `as_answer`, which checks that a `Value` really is a `Bool?`
and turns it into an `Option<bool>`. In lesson 02 the accessors such as
`as_bool()` and `tag()` did this sort of work, and there is one for an
`Option` too, `as_option()`:

```rs
/// A `Bool?`, which is `Some(true)`, `Some(false)` or `null`. `as_option` accepts `null` and `None` for `None`, and
/// `Some` with exactly one value, which `as_bool` then checks is `true` or `false`.
fn as_answer(value: &Value) -> Result<Option<bool>, Error> {
    value.as_option()?.map(Value::as_bool).transpose()
}
```

`as_option()` gives `None` for `null` or `None`, and for `Some(x)` it gives
the `x` inside, which can be of any type, so it is for us to check. We do that
with `map`, which calls `as_bool` on the `x` if there is one. That leaves an
`Option` of a `Result`, and `transpose` turns it inside out into the `Result`
of an `Option` that the function returns. If the value is not an `Option` at
all, `as_option()` says so, in the same words as `constructo check`:

```console
$ printf 'Some(true, false);
' | cargo run -q
ERROR: Constructor Some takes 1 value(s) but has 2 (<stdin>, line 1, col 12)
```

Notice that we still had to say what a `Bool?` is: an `Option`, with a `Bool`
inside. The typed version got all of this from the type-definitions. And the
error is a little less helpful:

```console
$ printf 'Some(true);\nnull;\nSome(maybe);\n' | cargo run -q
yes      (yes 1, no 0, unknown 0)
unknown  (yes 1, no 0, unknown 1)
ERROR: Expected Bool but found maybe (<stdin>, line 3, col 6)
```

The untyped reader does not know which consts exist, so `maybe` is just a
name to it, and only our check of the `Bool` inside rejects it.

Like the codec's reader, the runtime's `Reader` is also an iterator, of
`Result<Value, Error>`, so it can go straight into a `for` loop:

```rs
    for item in Reader::new(std::io::stdin().lock()) {
        let answer = as_answer(&item?)?;
        // DO SOMETHING WITH answer ...
    }
```

To see all the code in one place, follow [this link](untyped/src/main.rs).

## Where to go next?

Now you can read values one at a time from an input that may never end.

- The next step is to write Constructo data, which works one value at a time
  from the start. See [Writing Constructo files](../03-writing-constructo-files/README.md).
