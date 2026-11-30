# bookmarks-untyped: changing a preferences file without types

This is the finished program from [lesson 03a](../README.md). It reads the
file explorer's preferences file from
[lesson 01](../../01-preferences-file/README.md), adds a bookmark to it or
removes one, and writes the file back.

It does the same job as the
[typed program](../../03-writing-constructo-files/bookmarks/README.md) of
lesson 03, but it does not use `explorer.types` at all. Like the
[untyped program](../../02-reading-constructo-files/untyped/README.md) of
lesson 02, it works on the generic tree of values that the parser hands back.
It changes the bookmarks inside that tree, and writes the whole tree out again.

## What is in this folder

- `Cargo.toml`: the project description. Its one dependency is
  `constructo-runtime`, the crate that parses and writes Constructo text.
- `src/main.rs`: the program.
- `explorer.prefs`: a preferences file to change, the same one that lesson 01
  ends with.

To create a project like this yourself, start with:

```console
$ cargo new bookmarks-untyped
$ cd bookmarks-untyped
$ cargo add constructo-runtime@0.1.2
```

and copy `explorer.prefs` into the project folder.

## How the program works

**Arguments.** `main` expects three arguments: the file, the command `add` or
`remove`, and a folder. Anything else gets a usage message:

```console
$ cargo run -q -- explorer.prefs rename /home/user/Music
Usage: bookmarks-untyped FILE (add|remove) FOLDER
```

**Reading.** `edit_bookmarks` reads the file into a string and calls
`parse_one`, which gives back one `Value`. It checks that the value is a
`Preferences` tag followed by a record, and otherwise makes an error with the
runtime's `expected` function. Any error goes back to `main`, which prints it
in the same form as `constructo check`, and nothing is written.

**Finding the bookmarks.** `require_field_mut("bookmarks")` and
`as_array_mut()` are the mutable twins of `require_field` and `as_array` from
lesson 02. They make the same checks and give the same errors, but return a
`&mut Vec<Value>` that the program can change. The program then checks that
every bookmark is a string.

**Changing.** `add` pushes `string(folder)`, a new string value, onto the end
of the list, unless the folder is there already. `remove` keeps every bookmark
except that folder. Both compare the bookmarks with `as_str`.

**Writing.** `write_text` turns the tree back into Constructo text, ending
with `;` and a new line, and the program writes it over the original file.

## Running it

From this folder:

```console
$ cargo run -q -- explorer.prefs add /home/user/Music
$ cat explorer.prefs
Preferences {
    show_hidden: true,
    symlinks: Follow,
    sort_by: Name,
    folders_first: true,
    layout: Icons,
    start_folder: "/home/user",
    bookmarks: ["/home/user/Documents", "/home/user/Downloads", "/home/user/Music"]
};
$ cargo run -q -- explorer.prefs remove /home/user/Music
```

Leave out `-q` to see Cargo's own messages, which are useful the first time,
when it downloads `constructo-runtime` and compiles everything.

Unlike lesson 03, `true` stays `true`: the tree keeps the tag as it was
written. The comma after the last field has still gone, and comments, if the
file had any, are lost as before. The lesson explains why.

## Things to try

- Misspell `Follow` in the file and then add a bookmark. Unlike the typed
  program, this one succeeds and keeps the misspelling, because it never
  looks at `symlinks`. Check the result with `constructo check`, using the
  `explorer.types` of lesson 03.
- Put a number among the bookmarks and add a bookmark. This time the program
  reports the error and leaves the file alone.
- Add a comment to the file and then add a bookmark. The comment is gone.
