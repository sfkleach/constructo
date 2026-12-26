# Lesson 02b: Querying the Bookmarks

## Overview

In lesson 02 we wrote a Rust program to get at the values in a preferences file.
That is the right thing to do when a program needs the preferences, but it is a
lot of work when we only want to look something up. The `constructo query`
command answers that sort of question from the terminal, without writing a
program.

In this side-quest we use it to pull the bookmarks out of the preferences file.

## Prerequisites

You need the `constructo` tool, which
[lesson 00](../00-getting-started/README.md) explains how to install, and you
need to have met the preferences file in
[lesson 01](../01-preferences-file/README.md). You do not need any Rust.

This folder has its own copies of the two files from lesson 01,
[explorer.types](explorer.types) and [explorer.prefs](explorer.prefs). Run the
commands below from inside this folder.

## Asking for the values

A query is an expression that we give with the `-e` option. It is followed by
the files to query, types files first, just as with `constructo check`. The
simplest query is `#values`:

```console
$ constructo query -e '#values' explorer.types explorer.prefs
Preferences {
    show_hidden: true,
    symlinks: Follow,
    sort_by: Name,
    folders_first: true,
    layout: Icons,
    start_folder: "/home/user",
    bookmarks: ["/home/user/Documents", "/home/user/Downloads"]
};
```

`#values` stands for all the values in the files, one after another. We call
such a sequence a _stream_. Our file holds only one value, so the query gives
back that one value. If we named several preferences files, the stream would
hold the values of them all.

Notice the single quotes around the query. They stop the shell from treating
characters such as `#`, `|` and `(` as instructions to itself.

## Taking one field

We want the bookmarks, not the whole of the preferences. The method `map` turns
each value of a stream into something else. What it turns it into is given by a
small function, written like this:

```
|p| p.bookmarks
```

Read this as "given a value, call it `p`, and give back its `bookmarks` field".
The name `p` is our own arbitrary choice.

```console
$ constructo query -e '#values.map(|p| p.bookmarks)' explorer.types explorer.prefs
["/home/user/Documents", "/home/user/Downloads"];
```

The result is one array, because the stream has one value and `map` gives one
result for each value.

## One bookmark at a time

Usually we want the bookmarks themselves rather than the arrays that hold them.
The method `flat_map` is like `map`, but when the function gives back an array,
it puts the items of the array into the stream one by one:

```console
$ constructo query -e '#values.flat_map(|p| p.bookmarks)' explorer.types explorer.prefs
"/home/user/Documents";
"/home/user/Downloads";
```

Now the stream holds two strings, and each is written with its own `;`, just as
values are in a Constructo file.

## Keeping only some of them

The method `filter` keeps the values for which a function gives `true`. Here we
keep the bookmarks that mention `Documents`:

```console
$ constructo query -e '#values.flat_map(|p| p.bookmarks).filter(|b| b.contains("Documents"))' explorer.types explorer.prefs
"/home/user/Documents";
```

Methods are applied from left to right, each to the result of the one before.
So this query reads: take the values, spread out their bookmarks, and keep the
ones that contain `Documents`. If no bookmark matches, the stream is empty and
nothing is printed.

## Counting them

The method `count` replaces a whole stream with the number of values in it:

```console
$ constructo query -e '#values.flat_map(|p| p.bookmarks).count()' explorer.types explorer.prefs
2;
```

## Catching mistakes

Suppose we forget the `s` at the end of `bookmarks`:

```console
$ constructo query -e '#values.flat_map(|p| p.bookmark)' explorer.types explorer.prefs
ERROR: This record has no field bookmark (explorer.prefs, line 1, col 1)
```

The mistake was found only when the query reached a value, and the message
points at the preferences file, although the file is not at fault. But we can
catch the problem earlier by telling `constructo` the type of the values with
the `--type` option. And this would be a very good idea on a much larger and
more complex example:

```console
$ constructo query --type Preferences -e '#values.flat_map(|p| p.bookmark)' explorer.types explorer.prefs
ERROR: No constructor of Preferences has a field or a parameter bookmark (<query>, line 1, col 24)
```

Now the query is checked against the type before any value is read. The message
points into the query, at the place where the mistake is. This is well worth
doing for a query that you mean to keep or to run on a large amount of data.

## Passing the bookmarks to other programs

So far the results have been written as Constructo values, with quotes and
semicolons, so that they could be read back in. That gets in the way of the
usual command-line tools. Here `grep` finds the bookmark that we want, but
gives it back with its quotes and its `;`:

```console
$ constructo query -e '#values.flat_map(|p| p.bookmarks)' explorer.types explorer.prefs | grep Down
"/home/user/Downloads";
```

The `--raw-output` option, or `-r` for short, writes a string as its plain
text, one to a line, with no quotes and no `;`:

```console
$ constructo query -r -e '#values.flat_map(|p| p.bookmarks)' explorer.types explorer.prefs
/home/user/Documents
/home/user/Downloads
```

Now `grep` gives back the bookmark itself, ready for the next tool in the
pipeline:

```console
$ constructo query -r -e '#values.flat_map(|p| p.bookmarks)' explorer.types explorer.prefs | grep Down
/home/user/Downloads
```

Only a result that is itself a string is written as plain text. An array keeps
its quotes, which is another reason to spread the bookmarks out with
`flat_map`:

```console
$ constructo query -r -e '#values.map(|p| p.bookmarks)' explorer.types explorer.prefs
["/home/user/Documents", "/home/user/Downloads"]
```

So should you keep bookmarks with `filter` or with `grep`? Both work. A
`filter` is part of the query, so `--type` checks it, and it can look at any
part of a value, not only at text. `grep` is the natural choice when the rest
of the job is done by other command-line tools anyway.

The `-r` option needs `constructo` 0.3.0 or later. Its companion, `-0`, ends
each result with a NUL character in place of a new line, for tools such as
`xargs -0`, so that even a bookmark with a new line in it arrives in one piece.
The [query spec](../../specs/query-command.md#output-for-other-programs) has
the details.

## Recap, What We Learned

- **`constructo query -e EXPR FILES...`** looks things up in Constructo files
  without a program.
- **`#values`** is the stream of the values in the files.
- **`map`** turns each value into something else, and **`flat_map`** also
  spreads out the arrays that it gets.
- **`filter`** keeps some of the values, and **`count`** counts them.
- **`--type`** checks the query against the types before it runs.
- **`-r`, `--raw-output`** writes strings as plain text, so the results can be
  piped into tools such as `grep`.

## Where to go next

The query language can do much more than this, including searching through
data that is nested to any depth. The
[query spec](../../specs/query-command.md) describes all of it.

To carry on with the main questline, go to
[lesson 03, Writing Constructo files](../03-writing-constructo-files/README.md).
