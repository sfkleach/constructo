# Lesson 02: Reading Constructo Files

## Overview

In lesson 01, we created a preferences file for a file explorer application
using Constructo. In this lesson, we will learn how to read in that data and use
it. The programming language we are using is Rust - at the time of writing that
is the only language that knows about Constructo.

We will cover:
- How to load a Constructo file, without using any type-definitions and how to
  access its contents.
- How to load a Constructo file using type-definitions and how to access its contents.
- Compare the two approaches: with and without type-definitions and discuss
  their pros and cons.

## Prerequisites

This lesson involves writing a small program, so you need to be able to
program in Rust. You don't need to be an expert: if you are comfortable with
functions, `match`, `Result` and the `?` operator, you know enough to follow
along.

You also need Rust's build tool, `cargo`, installed on your computer. The
usual way to get it is with [rustup](https://rustup.rs), which installs the
Rust compiler and `cargo` together. To check that it is ready, run:

```console
$ cargo --version
```

If that prints a version number, you are all set. You will also need the
`constructo` tool from lesson 01 for the second half of this lesson, where we
use the type-definitions. If you want to know how to install the `constructo`
tool, please see [lesson 00, Getting Started](../00-getting-started/README.md).

## A reminder of our preferences file format

Our running example is the preferences file for a imaginary, simple File
Explorer, representing show/hide flags, sorting criteria and so on. An
example looks something like the following.

```
Preferences {
    show_hidden: true,
    symlinks: Follow,
    sort_by: Name,
    folders_first: true,
    layout: Icons,
    start_folder: "/home/user",
    bookmarks: ["/home/user/Documents", "/home/user/Downloads"],
};
```

## Reading data without any type definition [Rust]

In this lesson we build up the program step by step. But you can follow along in
the [complete study project](untyped/README.md) as an alternative. 

The simplest way to read in Constructo data is from a string, without any
type-definition. This will give us a tree of neutral generic data. To do
this we will need the `constructo-runtime` crate for our parser and the 
generic data types. As we will quickly see, the disadvantage is that we need
to do a lot of programming to extract the data in a convenient way.

So let's get set up with a `main` function that takes a file-path as an 
argument, hands off to `read_preferences` that reads the file in as a string
and then parses that string:

```rs
use constructo_runtime::codec::{parse_one, Error};
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("Usage: read-prefs-untyped FILE");
        return ExitCode::FAILURE;
    };
    match read_preferences(&path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Report the error in the same form as `constructo check` does.
            match error.pos() {
                Some(pos) => eprintln!("ERROR: {} ({path}, {pos})", error.message()),
                None => eprintln!("ERROR: {} ({path})", error.message()),
            }
            ExitCode::FAILURE
        }
    }
}

fn read_preferences(path: &str) -> Result<(), Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(e.to_string()))?;

    // The parser only knows the syntax: it hands back a tree of values.
    let prefs = parse_one(&text)?;

    // FETCH AND PRINT OUT CONTENTS ...
}
```

The `Error` type comes from `constructo-runtime`. It is what `parse_one` returns
when the text is not valid Constructo, and it holds a message and, usually, the
line and column where things went wrong. We use it for our own errors too, so
that every error is reported in the same way, and in the same form as
`constructo check` reports them.

Now we have the parsed contents in `prefs`, which is a `Value`. A `Value` has
_accessors_ for getting at what is inside it. Some are simple lookups that
return an `Option`, such as `tag()` for the tag of a tagged value. The others
return a `Result`: they say what we expect to find, and if we are wrong the
error says what and where. We will need to import the `Value` type itself
too, and `ValueKind`, which says what kind of value it is, along with
`expected`, which makes an error that says what we expected and what we found
instead:

```rs
use constructo_runtime::ast::{Value, ValueKind};
use constructo_runtime::codec::{expected, parse_one, Error};
```

And then we can fill in the first part of `read_preferences` by making sure
the value is `Preferences { ... }`. `members()` gives the fields of a record,
so it is `None` if there is no record after the tag.

```rs
fn read_preferences(path: &str) -> Result<(), Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(e.to_string()))?;

    // The parser only knows the syntax: it hands back a tree of values.
    let prefs = parse_one(&text)?;

    // We expect `Preferences { ... }`, so we must check the tag and the body.
    if prefs.tag() != Some("Preferences") || prefs.members().is_none() {
        return Err(expected("Preferences { ... }", &prefs));
    }

    // TO BE CONTINUED ...
}
```

Next we extract the `show_hidden` field and turn it into a `bool`:

```rs
    let show_hidden = prefs.require_field("show_hidden")?.as_bool()?;
```

`require_field("show_hidden")` finds the field, or gives an error such as
`Missing field show_hidden in Preferences` if it is not there. Then
`as_bool()` turns it into a `bool`, or gives an error such as
`Expected Bool but found yes`. Each `?` passes an error straight back to
`main`. In lesson 01 we wrote `true`, but `as_bool()` also accepts `True`.

The strings and the list of bookmarks work the same way, with `as_str()` and
`as_array()`:

```rs
    let start_folder = prefs.require_field("start_folder")?.as_str()?;
    let bookmarks = prefs
        .require_field("bookmarks")?
        .as_array()?
        .iter()
        .map(Value::as_str)
        .collect::<Result<Vec<_>, _>>()?;
```

The settings that pick from a fixed set of options are different. The runtime
does not know our types, so it cannot know that `symlinks` must be `Show`,
`Follow` or `Hide`. We have to check that ourselves, so we write a small helper
function that accepts a tag from a given list. It cannot simply use `tag()`,
which gives the name whatever follows it, so `Follow(123)` would get through.
Instead it looks at the kind of the value, and accepts a tag only when nothing
follows it, which is what `body: None` says. For anything else it gives the
same error as `constructo check` would:

```rs
/// A tag that must be one of `choices`, such as `Follow` for the symlinks.
fn one_of<'a>(value: &'a Value, choices: &[&str]) -> Result<&'a str, Error> {
    match &value.kind {
        ValueKind::Tagged { name, body } if choices.contains(&name.as_str()) => match body {
            None => Ok(name),
            Some(_) => Err(Error::at(value.pos, format!("Constructor {name} takes no fields"))),
        },
        _ => Err(expected(&format!("one of {}", choices.join(", ")), value)),
    }
}
```

```rs
    let symlinks = one_of(prefs.require_field("symlinks")?, &["Show", "Follow", "Hide"])?;
```

Notice that the list `Show`, `Follow`, `Hide` is a copy of what we already
wrote in `explorer.types`. If we ever add an option there, we must remember
to add it here too. 

To see all the code in one place, follow [this link](untyped/src/main.rs).

## Reading data using our type definitions [Rust]

Although this approach works, it doesn't look very elegant to work with. What 
we would like to do is to read it in and put the data into a matching Rust
enum/struct. 

So `constructo codegen` takes advantage of the type definitions to automatically
generate enums and structs to hold the data in. To generate the code use the
`codegen` subcommand like this - try it now.

```console
$ constructo codegen --lang=rust explorer.types > src/explorer.rs
```

The generated code is rather compact and takes a bit of effort to read.
Fortunately you don't have to read it yourself. It is designed to be
incorporated into your project as is. For each Contructo type-definition it
synthesizes a struct or enum for you. In this case the generated file begins by
defining `pub struct Preferences`, `pub enum Symlinks`, `pub enum SortKey` and
`pub enum Layout`. 

In addition it defines a `codec()` function that returns a coder/decoder 
instance that knows how to parse and render these synthesized types. So the
read_preferences function in this style now looks like this:

```rs
fn read_preferences(path: &str) -> Result<(), Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(e.to_string()))?;

    // The codec knows the types, so it hands back a `Preferences`, or an error.
    let prefs: Preferences = explorer::codec().read(&text)?;

    // TO BE CONTINUED
}
```

What is the key difference from the untyped version? It is that the
`codec().read(&text)` returns the Preferences data in the expected place. So now
accessing the data is much simpler. For example, getting the `show_hidden` 
field is just `prefs.show_hidden`:

Here is the whole of the function written in this style.

```rs
fn read_preferences(path: &str) -> Result<(), Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(e.to_string()))?;

    // The codec knows the types, so it hands back a `Preferences`, or an error.
    let prefs: Preferences = explorer::codec().read(&text)?;

    println!("Show hidden files: {}", prefs.show_hidden);
    println!("Symbolic links:    {:?}", prefs.symlinks);
    println!("Sort by:           {:?}", prefs.sort_by);
    println!("Folders first:     {}", prefs.folders_first);
    println!("Layout:            {:?}", prefs.layout);
    println!("Start folder:      {}", prefs.start_folder);
    println!("Bookmarks:");
    for bookmark in &prefs.bookmarks {
        println!("  - {bookmark}");
    }
    Ok(())
}
```

To read all the code, take a look at our [example typed solution](typed/README.md).


## Comparing the untyped and typed solutions

Both programs print the same thing when the file is right. The difference
shows when the file is wrong, and when the types change.

**Who does the checking.** In the untyped version, every check is code that we
wrote: the tag, each field, each option list. Anything we forgot to check, we
silently accept. For example, add a field `colour: Blue,` to `explorer.prefs`,
on a line of its own after `layout`, and run both programs. The untyped
version prints the preferences as if nothing were wrong. The typed version
stops with:

```
ERROR: Unknown field colour in Preferences (explorer.prefs, line 7, col 5)
```

The typed version does not need us to remember anything: the codec checks the
whole file against `explorer.types`, in the same way as `constructo check`
does, and reports problems in the same words.

**Where the types live.** In the untyped version, the option lists such as
`Show`, `Follow`, `Hide` are copies of what is in `explorer.types`, and so are
the field names. When the types change, the copies quietly go out of date. In
the typed version, `explorer.types` is the only place they are written. When
it changes, we run `constructo codegen` again, and if our program uses
something that no longer exists, such as a field that has been renamed, it no
longer compiles. The compiler finds the mistake rather than the user.

**What we get back.** The untyped version gives us strings, so `symlinks` is
`"Follow"`, and every part of the program that uses it has to compare strings.
The typed version gives us `Symlinks::Follow`, a Rust enum, so a `match` on it
must cover every option and a misspelt option is a compile error.

**What it costs.** The typed version has an extra step, running `codegen`, and
an extra file in the project that we must not edit by hand. The untyped version
needs neither, and works on any Constructo file at all, even one with no
type-definitions.

| | Untyped | Typed |
|---|---|---|
| Checking the file | The code we write | Generated from `explorer.types` |
| Unknown fields | Silently accepted | Reported as errors |
| Option lists and field names | Copied into the program | Written once, in `explorer.types` |
| When the types change | Update the copies by hand | Run `codegen` again and recompile |
| What a setting looks like | A string, such as `"Follow"` | An enum, such as `Symlinks::Follow` |
| Extra steps | None | Run `constructo codegen` |
| Works without types | Yes | No |

So when should we use each? If a program reads one kind of file, whose types
we know, the typed approach is nearly always the better choice: it is shorter,
it checks more, and it keeps the program in step with the types. The untyped
approach is for programs that must work on any Constructo file, such as a
tool that pretty-prints a file or searches through it, or for a quick look
at some data before we have written the types for it.

## Where to go next?

Now you have seen how we can read Constructo data from files and put the data
into Rust variables. 

- The next step is figure how to write Rust variables into Constructo data files.
  See [Writing Constructo files](../03-writing-constructo-files/README.md).
- You might want to go deeper and learn how to read values one at a time from
  a stream that may never end. See
  [Reading Constructo values from a stream](../02a-reading-from-streams/README.md).
- You might only want to look something up in a file, without writing a program.
  See [Querying the bookmarks](../02b-querying-bookmarks/README.md).
