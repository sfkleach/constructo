# Lesson 03a: Reading, Modifying and Writing Untyped Constructo Documents

## Overview

In [lesson 03](../03-writing-constructo-files/README.md) we saw how to use
the generated, typed codec to perform a round-trip of a Preferences file. In
this side-quest we do the same job without any type-definitions, using the
generic tree of values that we met in the
[untyped half of lesson 02](../02-reading-constructo-files/untyped/README.md).

The program is the same as in lesson 03: it reads the preferences file, adds
a bookmark or removes one, and writes the file back. What changes is how much
of the work the program has to do for itself, and what the round-trip keeps.


## Setting up the project

Our program is called `bookmarks-untyped`. It takes the same arguments as
`bookmarks` in lesson 03:

```console
$ cargo run -- explorer.prefs add /home/user/Music
```

There are no types this time, so there is no code to generate. We only need
`constructo-runtime` and a copy of `explorer.prefs`:

```console
$ cargo new bookmarks-untyped
$ cd bookmarks-untyped
$ cargo add constructo-runtime@0.2.0
```

You can follow along in the [complete study project](bookmarks-untyped/README.md)
as an alternative.

## Reading, changing and writing

The `main` function is the same as in lesson 03, apart from the name in the
usage message, so we go straight to `edit_bookmarks`. We need four things from
the runtime:

```rs
use constructo_runtime::codec::{expected, parse_one, string, write_text, Error};
```

The first step is reading. As in lesson 02, `parse_one` gives us a single
`Value`, and since the parser knows nothing of our types, we check the outline
ourselves: a `Preferences` tag followed by a record. We make the tree mutable,
because we are going to change it:

```rs
fn edit_bookmarks(path: &str, add: bool, folder: &str) -> Result<(), Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(e.to_string()))?;

    // The parser only knows the syntax: it hands back a tree of values.
    let mut prefs = parse_one(&text)?;

    // We expect `Preferences { ... }`, so we must check the tag and the body.
    if prefs.tag() != Some("Preferences") || prefs.members().is_none() {
        return Err(expected("Preferences { ... }", &prefs));
    }

    // TO BE CONTINUED ...
}
```

The second step is finding the bookmarks. In lesson 02 we used
`require_field` and `as_array`, which only let us look. Their twins
`require_field_mut` and `as_array_mut` make the same checks and give the same
errors, but hand back something we can change: here a `&mut Vec<Value>`. We
also check that every bookmark is a string, so that a file such as
`bookmarks: ["/a", 42]` is reported rather than quietly kept:

```rs
    // Find the bookmarks in the tree, as something we can change, and check
    // that each of them is a string.
    let bookmarks = prefs.require_field_mut("bookmarks")?.as_array_mut()?;
    for bookmark in bookmarks.iter() {
        bookmark.as_str()?;
    }
```

The third step is changing them. This is nearly the code of lesson 03, but the
items of the list are `Value`s rather than `String`s. We compare each one as a
string with `as_str`, and we make a new value from the folder with the
runtime's `string` function:

```rs
    // Change them. Each bookmark is a value, so we compare it as a string, and
    // make a value from the folder to add it.
    if add {
        if !bookmarks.iter().any(|b| b.as_str().ok() == Some(folder)) {
            bookmarks.push(string(folder));
        }
    } else {
        bookmarks.retain(|b| b.as_str().ok() != Some(folder));
    }
```

The last step is writing. `write_text` turns a list of values back into
Constructo text, each one ending with `;` and a new line. We have one value,
so we give it a list of one:

```rs
    // Write the whole tree back as Constructo text.
    let text = write_text(std::slice::from_ref(&prefs));
    std::fs::write(path, text).map_err(|e| Error::new(e.to_string()))?;
    Ok(())
}
```

Notice that we changed the bookmarks _inside_ the tree, and wrote the whole
tree back. We never looked at the other settings at all.

## Trying it out

Add a bookmark and look at the file:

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
```

Then take it away again:

```console
$ cargo run -q -- explorer.prefs remove /home/user/Music
```

## What this round-trip keeps, and what it loses

Compare the result with lesson 03. This time `show_hidden: true` is still
`true`. The tree records the tag exactly as it was written, and the program
did not turn it into a `bool`, so nothing forgot the spelling.

The other two losses of lesson 03 are still there:

- The comma after the last field has gone.
- If the file had any comments, they have gone too.

The tree holds values, not text, so it has no room for comments or layout.

The bigger difference is in what the program lets through. It checks only the
parts it touches: the outline and the bookmarks. Everything else is copied
from the tree it read into the file it writes, right or wrong. Try a file
with a misspelt option and a field that the types do not have:

```
// My preferences.
Preferences {
    show_hidden: true,
    symlinks: Folow,
    sort_by: Name,
    folders_first: true,
    layout: Icons,
    colour: Blue,
    start_folder: "/home/user",
    bookmarks: ["/home/user/Documents", "/home/user/Downloads"]
};
```

Adding a bookmark succeeds, and the file it writes still has `Folow` and
`colour: Blue`, without the comment. `constructo check` would reject the file
before and after:

```console
$ constructo check explorer.types explorer.prefs
```

(`explorer.types` is in the folder of lesson 03.)

That can be a strength or a weakness. A program that only cares about the
bookmarks can leave the rest of the file alone, even settings it has never
heard of, such as those added by a newer version of the explorer. But nothing
stops it from writing out a file that is wrong, because it never knew what
right looked like. The typed codec of lesson 03 would have stopped at `Folow`
and written nothing.

## Things to try

- Add a bookmark that is already there, and remove one that is not. As in
  lesson 03, the file is written again but the list does not change.
- Put a number in the bookmarks, such as `bookmarks: ["/a", 42]`, and add a
  bookmark. The program stops with
  `ERROR: Expected String but found Nat (explorer.prefs, line ..., col ...)`
  and writes nothing.
- Delete the `bookmarks` line. The program stops with
  `ERROR: Missing field bookmarks in Preferences (...)`. Could it sensibly add
  the field instead? Try it with `members_mut`... and you will find there is no
  such accessor. Changing the shape of the tree, rather than a value inside it,
  is a job for `match` on the value's `kind`.
- Change the tag to `Prefs`. The program reports
  `ERROR: Expected Preferences { ... } but found Prefs (...)`.
