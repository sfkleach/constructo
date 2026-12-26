# Task: Lesson 02b, querying the bookmarks

This side-quest introduces `constructo query`, which no lesson runs yet. It uses the preferences file of
[lesson 01](../../teach/01-preferences-file/README.md) to pull out the bookmarks, so the reader meets a query on data
that they already know. It needs no Rust.

## The query to reach

```console
$ constructo query -e '#values.flat_map(|p| p.bookmarks)' explorer.types explorer.prefs
"/home/user/Documents";
"/home/user/Downloads";
```

## A route to it

Build the query up a step at a time, running each one:

1. `#values` is the stream of the values in the input files. On its own it prints the preferences back.
2. `#values.map(|p| p.bookmarks)` takes one field from each value. The result is still one array per value.
3. `#values.flat_map(|p| p.bookmarks)` gives the bookmarks themselves, one at a time.
4. `#values.flat_map(|p| p.bookmarks).filter(|b| b.contains("Documents"))` keeps only some of them.
5. `#values.flat_map(|p| p.bookmarks).count()` counts them.

Then show what naming the type adds. With `--type Preferences`, a misspelt field is reported before any value is
read:

```console
$ constructo query --type Preferences -e '#values.flat_map(|p| p.bookmark)' explorer.types explorer.prefs
ERROR: No constructor of Preferences has a field or a parameter bookmark (<query>, line 1, col 24)
```

Finally, pipe the bookmarks through `grep`. Without `-r` they come out with their quotes and `;`, and with it as plain
text:

```console
$ constructo query -r -e '#values.flat_map(|p| p.bookmarks)' explorer.types explorer.prefs | grep Down
/home/user/Downloads
```

## Notes for the author

- These commands and their output were tried with `constructo` 0.2.1, except for `-r`, which first ships in 0.3.0
  and was tried with a build of `main` after pull request 38. Try it again with the released 0.3.0.
- Keep to `map`, `flat_map`, `filter` and `count`. Recursive data and `walk_match` belong to
  [lesson 04b](lesson-04b-querying-recursive-data.md).
- Point the reader to the [query spec](../../specs/query-command.md) for the rest of the language.
