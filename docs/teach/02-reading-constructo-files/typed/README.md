# read-prefs-typed: reading preferences with type-definitions

This is the finished program from the second half of
[lesson 02](../README.md). Like the [untyped program](../untyped/README.md), it
reads the file explorer's preferences file from
[lesson 01](../../01-preferences-file/README.md) and prints what it found.

It is _typed_: it uses `explorer.types`. The `constructo codegen` command turns
the type-definitions into Rust code, a struct or enum for each type and a
_codec_ that reads Constructo text into them. The program itself does no
checking at all: the codec checks the file against the types, and either hands
back a `Preferences` or an error.

## What is in this folder

- `Cargo.toml`: the project description. Its one dependency is
  `constructo-runtime`, which the generated code needs.
- `explorer.types`: the type-definitions from lesson 01.
- `src/explorer.rs`: the code that `constructo codegen` generated from
  `explorer.types`. Do not edit it.
- `src/main.rs`: the program.
- `explorer.prefs`: a preferences file to read, the same one that lesson 01
  ends with.

To create a project like this yourself, start with:

```console
$ cargo new read-prefs-typed
$ cd read-prefs-typed
$ cargo add constructo-runtime@0.1.2
```

Then copy `explorer.types` into the project folder and generate the code from
it:

```console
$ constructo codegen --lang=rust explorer.types > src/explorer.rs
```

Run that command again whenever you change `explorer.types`.

## How the program works

**The generated code.** `src/explorer.rs` starts with the Rust types that match
the type-definitions:

```rs
pub struct Preferences {
    pub show_hidden: bool,
    pub symlinks: Symlinks,
    pub sort_by: SortKey,
    pub folders_first: bool,
    pub layout: Layout,
    pub start_folder: String,
    pub bookmarks: Vec<String>,
}

pub enum Symlinks {
    Show,
    Follow,
    Hide,
}
```

and similarly for `SortKey` and `Layout`. (The real file spells the types out
in full, such as `::std::primitive::bool`, so that nothing in your program can
get in their way.) The rest of the file is the codec, which you get from the
function `explorer::codec()`. You do not need to read that part.

The program brings the generated code in as a module:

```rs
#[rustfmt::skip]
mod explorer;
```

The `#[rustfmt::skip]` stops `cargo fmt` from reformatting the generated file,
because generated code is not to be edited, even by a formatter.

**Reading.** `read_preferences` reads the whole file into a string and asks the
codec for a `Preferences`:

```rs
let prefs: Preferences = explorer::codec().read(&text)?;
```

That one line does everything the untyped program had to do by hand. It parses
the text, checks it against the types in the same way as `constructo check`,
and builds the struct. If anything is wrong, the `?` passes the error back to
`main`, which prints it in the same form as `constructo check`.

**Printing.** The settings are now ordinary Rust fields, such as
`prefs.show_hidden`, which is a `bool`. The options are enums, and the program
prints them with `{:?}`, which shows an enum's name, such as `Follow`.

## Running it

From this folder, run the program with the preferences file as its argument.
The `--` separates Cargo's own options from the arguments for the program:

```console
$ cargo run -- explorer.prefs
Show hidden files: true
Symbolic links:    Follow
Sort by:           Name
Folders first:     true
Layout:            Icons
Start folder:      /home/user
Bookmarks:
  - /home/user/Documents
  - /home/user/Downloads
```

The first time, Cargo downloads `constructo-runtime` and compiles everything,
so expect some extra messages before the output. Add `-q` (`cargo run -q --
explorer.prefs`) to hide them.

## Things to try

Edit a copy of `explorer.prefs` and see how the program reacts. Try the same
edits with the untyped program and compare.

Misspell an option, for example `symlinks: Folow`:

```console
$ cargo run -q -- explorer.prefs
ERROR: Unknown constructor Folow (explorer.prefs, line 3, col 15)
```

Use an option that exists, but for a different setting, such as
`symlinks: Icons`. The untyped program can only say that `Icons` is not in its
list; the codec knows which type `Icons` belongs to:

```console
$ cargo run -q -- explorer.prefs
ERROR: Expected Symlinks but found Icons of type Layout (explorer.prefs, line 3, col 15)
```

Delete the `layout` line:

```console
$ cargo run -q -- explorer.prefs
ERROR: Missing field layout in Preferences (explorer.prefs, line 1, col 1)
```

Add a field that does not exist, on a line of its own after `layout`, such as
`colour: Blue,`. The untyped program accepted this without a word; the typed
one does not:

```console
$ cargo run -q -- explorer.prefs
ERROR: Unknown field colour in Preferences (explorer.prefs, line 7, col 5)
```

Finally, change the types instead of the data. Rename the field `layout` to
`view` in `explorer.types`, run `constructo codegen` again, and build the
program. This time the error comes from the Rust compiler, because `main.rs`
still uses `prefs.layout`. The types and the program cannot drift apart
without you noticing.
