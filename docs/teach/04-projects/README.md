# Lesson 04: Projects

## Objective: keep several types files together

So far all of our types have lived in one file, `explorer.types`, and every
command has named it:

```console
$ constructo check explorer.types explorer.prefs
```

That is fine for four small types. But type-definitions grow, and as they grow
it makes sense to split them into several files, just as you would split a
program into several modules. Once there is more than one file, every command
has to name all of them, in every place you run it, and forgetting one is an
easy mistake to make.

A _project_ fixes that. It is a folder with a file called `constructo.toml`
in it, which gives the project a name and says which files in the folder hold
its types. From then on a command only has to name the folder.

In this lesson we split `explorer.types` into two files, make them into a
project, and use the project to check our preferences file and to generate
code. Projects can also import other projects, but we leave that for a later
lesson: this one is entirely self-contained.

## Splitting the types

Make a new folder called `explorer` and copy in `explorer.prefs` from
[lesson 01](../01-preferences-file/README.md). Then split the type-definitions
of lesson 01 into two files. The first, `preferences.types`, holds the
preferences themselves:

```
// The preferences of an imaginary file explorer. The types of the options
// are in listing.types.
enum Preferences =
    Preferences {
        show_hidden: Bool,
        symlinks: Symlinks,
        sort_by: SortKey,
        folders_first: Bool,
        layout: Layout,
        start_folder: String,
        bookmarks: [String],
    };
```

The second, `listing.types`, holds the three types for the options, which are
all about how the listing looks:

```
// How to treat a symbolic link.
enum Symlinks = Show, Follow, Hide;

// What the listing is sorted by.
enum SortKey = Name, Size, Type, Modified;

// How the listing is laid out.
enum Layout = Icons, List, Columns;
```

Notice that `preferences.types` uses `Symlinks`, `SortKey` and `Layout`
without saying where they come from. In lesson 01 we saw that the order of
the definitions in a file does not matter. In the same way, it does not matter
which file a definition is in, as long as Constructo is given both files. If it
is given only one, it cannot find the other's types:

```console
$ constructo check preferences.types explorer.prefs
ERROR: Unknown type Symlinks (preferences.types, line 6, col 19)
ERROR: Unknown type SortKey (preferences.types, line 7, col 18)
ERROR: Unknown type Layout (preferences.types, line 9, col 17)
```

With both, all is well:

```console
$ constructo check preferences.types listing.types explorer.prefs
```

That works, but it is the long command that a project will save us from.

## Making the project

Inside the `explorer` folder, ask `constructo` to write a project-file:

```console
$ constructo project init
Wrote ./constructo.toml for the project example.explorer; change the name to the one that the project should have
```

Here is the part of `constructo.toml` that matters to us. The rest is a
commented-out example of an import, which we do not need:

```toml
[project]
# The full name of the project: two or more parts, separated by dots.
name = "example.explorer"
# The files that belong to the project, as glob patterns in the folder of the project.
include = ["**/*.types"]
exclude = []
```

It is a [TOML](https://toml.io) file with one table, `[project]`, and three
settings.

**`name`** is the name of the project. The tool made one up from the name of
the folder, and asks us to change it. A project name has two or more parts
separated by dots, like the name of a Java package or a reversed domain name,
such as `com.example.shapes`. The dots are required, so `explorer` on its own
will not do. Ours is a teaching project, so change the name to
`teach.explorer`:

```toml
name = "teach.explorer"
```

**`include`** says which files in the folder are types files. It is a list of
_glob patterns_. `*.types` matches any file whose name ends in `.types`, and
the `**/` in front of it means "in this folder, or in any folder inside it". So
the default picks up both of our files, and any more that we add later.

**`exclude`** is a list of patterns for files that match `include` but should
be left out. It is empty for now, but we will use it shortly.

## Checking with the project

Now, instead of naming the types files, we name the project's folder with
`--project`. Since we are inside the folder, that is `.`:

```console
$ constructo check --project=. explorer.prefs
```

As usual, no news is good news. To see what was checked, add `-v`:

```console
$ constructo check -v --project=. explorer.prefs
OK: . (project teach.explorer)
OK: ./listing.types (data-types)
OK: ./preferences.types (data-types)
OK: explorer.prefs (data-values, type-checked)
OK: checked 3 file(s) in 1 project(s)
```

The types files of the project come first, in order of their names, and then
the files named on the command line. You can also check the types on their
own, by leaving out the preferences file:

```console
$ constructo check --project=.
```

The folder does not have to be the current one. From the folder above, the
same check is:

```console
$ constructo check --project=explorer explorer/explorer.prefs
```

## Leaving files out

Suppose that, while trying out a new layout, we keep an old version of the
types in a folder called `old`:

```console
$ mkdir old
$ echo 'enum Layout = Icons, List;' > old/layout.types
```

The pattern `**/*.types` finds it, so the project now defines `Layout` twice:

```console
$ constructo check --project=. explorer.prefs
ERROR: Duplicate type Layout (./old/layout.types, line 1, col 6); first declared at ./listing.types, line 8, col 6
ERROR: Duplicate constructor Icons (./old/layout.types, line 1, col 15); first declared at ./listing.types, line 8, col 15
ERROR: Duplicate constructor List (./old/layout.types, line 1, col 22); first declared at ./listing.types, line 8, col 22
```

This is what `exclude` is for. Change it to leave out everything in `old`:

```toml
exclude = ["old/**"]
```

and the project is back to its two files:

```console
$ constructo check -v --project=. explorer.prefs
OK: . (project teach.explorer)
OK: ./listing.types (data-types)
OK: ./preferences.types (data-types)
OK: explorer.prefs (data-values, type-checked)
OK: checked 3 file(s) in 1 project(s)
```

Alternatively, we could have changed `include` to `["*.types"]`, which only
matches files in the project's own folder. Which is better depends on whether
you expect to organise the types into folders later.

## The project-file is strict

`constructo` checks the project-file as carefully as it checks your types. A
misspelt setting is not quietly ignored:

```toml
includes = ["**/*.types"]
```

```console
$ constructo check --project=. explorer.prefs
ERROR: unknown field `includes`, expected one of `name`, `include`, `exclude` (./constructo.toml, line 5, col 1)
```

and nor is a name without a dot:

```console
$ constructo check --project=. explorer.prefs
ERROR: Invalid project name "explorer": a project name needs a dot, as in "com.example", to tell it from a group name (./constructo.toml, line 3, col 8)
```

A problem with the project-file stops `constructo` before it reads any types,
and it finishes with the exit code 2 rather than 1. That tells a script that
the project itself was wrong, rather than the files it was checking.

## Generating code from a project

`constructo codegen` accepts `--project` too. In lesson 02 we generated the
Rust code for our types with:

```console
$ constructo codegen --lang=rust explorer.types > src/explorer.rs
```

With the project, the code for all of its types comes from:

```console
$ constructo codegen --lang=rust --project=. --out-file=src/explorer.rs
```

`--out-file` writes the file directly, and writes nothing at all if there is
an error. The generated code says where it came from in its first line:

```rust
//! Generated by constructo codegen from the project teach.explorer. Do not edit.
```

The code is the same as before: the split into two files is for the people who
read and write the types, and the program does not see it.

## Things to try

- Add a third types file, say `size.types`, with a new type such as
  `enum IconSize = Small, Medium, Large;`, and use it for a new field in
  `Preferences`. The project picks up the new file without any change to
  `constructo.toml`. Remember to add the field to `explorer.prefs` too.
- Put a data-value in a file that ends in `.types`, for example by copying
  `explorer.prefs` to `oops.types`. The project includes it as a types file,
  and `constructo` says so:
  `ERROR: The project includes this file as a types file but it holds data-values (./oops.types, line 1, col 1)`.
- Run `constructo project init` a second time. It sees that there is already a
  `constructo.toml` and leaves it alone.
- Move `listing.types` into a folder called `options`. Does the project still
  check? What happens if you change `include` to `["*.types"]`?

The [finished project](explorer/README.md) is in this lesson's folder.
