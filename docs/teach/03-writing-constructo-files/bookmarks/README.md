# bookmarks: changing a preferences file and writing it back

This is the finished program from [lesson 03](../README.md). It reads the file
explorer's preferences file from
[lesson 01](../../01-preferences-file/README.md), adds a bookmark to it or
removes one, and writes the file back.

It uses the code that `constructo codegen` generates from `explorer.types`,
just like the [typed program](../../02-reading-constructo-files/typed/README.md)
of lesson 02. The same codec that reads the file into a `Preferences` struct
also writes the struct back out as Constructo text.

## What is in this folder

- `Cargo.toml`: the project description. Its one dependency is
  `constructo-runtime`, which the generated code needs.
- `explorer.types`: the type-definitions from lesson 01.
- `src/explorer.rs`: the code that `constructo codegen` generated from
  `explorer.types`. Do not edit it.
- `src/main.rs`: the program.
- `explorer.prefs`: a preferences file to change, the same one that lesson 01
  ends with.

To create a project like this yourself, start with:

```console
$ cargo new bookmarks
$ cd bookmarks
$ cargo add constructo-runtime@0.1.1
```

Then copy `explorer.types` and `explorer.prefs` into the project folder and
generate the code from the types:

```console
$ constructo codegen --lang=rust explorer.types > src/explorer.rs
```

Run that command again whenever you change `explorer.types`.

## How the program works

**Arguments.** `main` expects three arguments: the file, the command `add` or
`remove`, and a folder. Anything else gets a usage message:

```console
$ cargo run -q -- explorer.prefs rename /home/user/Music
Usage: bookmarks FILE (add|remove) FOLDER
```

**Reading.** `edit_bookmarks` reads the file into a string and asks the codec
for a `Preferences`, as in lesson 02. If the file is not a valid preferences
file, the error goes back to `main`, which prints it in the same form as
`constructo check`, and nothing is written.

**Changing.** The bookmarks are an ordinary `Vec<String>`. `add` pushes the
folder onto the end, unless it is there already. `remove` keeps every bookmark
except that folder.

**Writing.** `codec.write(&prefs)` turns the struct back into Constructo text,
ending with `;` and a new line, and the program writes it over the original
file. Since the codec was generated from the types, what it writes always
matches them.

## Running it

From this folder:

```console
$ cargo run -q -- explorer.prefs add /home/user/Music
$ cat explorer.prefs
Preferences {
    show_hidden: True,
    symlinks: Follow,
    sort_by: Name,
    folders_first: True,
    layout: Icons,
    start_folder: "/home/user",
    bookmarks: ["/home/user/Documents", "/home/user/Downloads", "/home/user/Music"]
};
$ cargo run -q -- explorer.prefs remove /home/user/Music
```

Leave out `-q` to see Cargo's own messages, which are useful the first time,
when it downloads `constructo-runtime` and compiles everything.

Notice that `true` has become `True` and the comma after the last field has
gone. The program writes the data it read, not the text it read: `true` is the
prelude's name for the tag `True`, and a `bool` does not remember which
spelling was used. Comments, if the file had any, are lost in the same way.
The lesson explains this in more detail.

## Things to try

- Check that what the program wrote is still a valid preferences file:

  ```console
  $ constructo check explorer.types explorer.prefs
  ```

- Misspell `Follow` in the file and then add a bookmark. The program reports
  the error and leaves the file alone.
- Add a comment to the file and then add a bookmark. The comment is gone.
