# read-prefs-untyped: reading preferences without type-definitions

This is the finished program from the first half of
[lesson 02](../README.md). It reads the file explorer's preferences file from
[lesson 01](../../01-preferences-file/README.md), checks that each setting is
there and makes sense, and prints what it found.

It is _untyped_: it does not use `explorer.types` at all. The parser only knows
Constructo's syntax, so it hands the program a generic tree of values, and the
program has to check the shape of that tree for itself. That is the point of
the example: the second half of the lesson reads the same file with the help of
the type-definitions, and we compare the two.

## What is in this folder

- `Cargo.toml`: the project description. Its one dependency is
  `constructo-runtime`, the crate that parses Constructo text.
- `src/main.rs`: the program.
- `explorer.prefs`: a preferences file to read, the same one that lesson 01
  ends with.

To create a project like this yourself, start with:

```console
$ cargo new read-prefs-untyped
$ cd read-prefs-untyped
$ cargo add constructo-runtime@0.1.2
```

## How the program works

The program has three parts.

**Parsing.** `read_preferences` reads the whole file into a string and calls
`parse_one`, which parses exactly one value. The result is a `Value`: a
position in the file (line and column) plus a `ValueKind`, which says what kind
of value it is. A `ValueKind` is one of:

- `Nat`, `Int` or `Float`, for numbers.
- `Str`, for a string such as `"/home/user"`.
- `Array`, for a list such as `[ ... ]`.
- `Record`, for a record with no tag, such as `{ ... }`.
- `Tagged`, for anything with a tag. That includes `Preferences { ... }` and
  plain tags such as `Follow` and `Icons`. It also includes `true` and
  `false`, which are names the prelude gives to the tags `True` and `False`.

You could look inside a `Value` with `match`, but for reading data it is
easier to use its accessors. There are two sorts. The _lookups_ return an
`Option`, which is `None` when there is nothing there:

- `tag()` gives the tag of a tagged value, such as `"Follow"`.
- `members()` gives the fields of a record, with or without a tag.
- `field("layout")` gives the value of one field of a record.

The rest return a `Result`. They say what we expect, and if the value is not
what we expect, the error says what is wrong and where, in the same words as
`constructo check`:

- `require_field("layout")` is like `field`, but a missing field is an error.
- `as_str()` gives the text of a string.
- `as_array()` gives the items of a list.
- `as_bool()` gives a `bool`. It accepts `true` and `false`, and also `True`
  and `False`, because `true` and `false` are the names that Constructo's
  prelude gives to `True` and `False`.
- `as_u64()`, `as_i64()` and `as_f64()` give numbers. This program does not
  need them, but our preferences might one day include, say, a font size.

**Checking the shape.** The program first checks that the value is a
`Preferences` tag followed by a record. Then it reads each field with a chain
such as `prefs.require_field("start_folder")?.as_str()?`. Each `?` passes an
error straight back to `main`, which prints it in the same form as
`constructo check`.

The runtime cannot check the options for us, because it does not know our
types. So the program has one small function of its own, `one_of`, which
accepts a tag from a given list, such as `Show`, `Follow` or `Hide`, and
otherwise makes an error with the runtime's `expected` function.

Every field is checked before anything is printed, so the program never
prints half of the preferences and then stops.

**Printing.** Once every field has been checked, the program prints them.

## Running it

You need Rust and Cargo installed (see <https://rustup.rs>). From this folder,
run the program with the preferences file as its argument. The `--` separates
Cargo's own options from the arguments for the program:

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

Edit a copy of `explorer.prefs` and see how the program reacts.

Misspell an option, for example `symlinks: Folow`:

```console
$ cargo run -q -- explorer.prefs
ERROR: Expected one of Show, Follow, Hide but found Folow (explorer.prefs, line 3, col 15)
```

Delete the `layout` line:

```console
$ cargo run -q -- explorer.prefs
ERROR: Missing field layout in Preferences (explorer.prefs, line 1, col 1)
```

Remove the comma after `Icons`. This is a syntax error, so the parser reports
it before our checks run:

```console
$ cargo run -q -- explorer.prefs
ERROR: Expected comma or '}' (explorer.prefs, line 7, col 5)
```

Now add a field that does not exist, such as `colour: Blue,`. The program
prints the preferences as if nothing were wrong, because it only looks for the
fields it knows about. `constructo check explorer.types explorer.prefs` would
reject the same file. Questions like this are what the comparison at the end of
the lesson is about.
