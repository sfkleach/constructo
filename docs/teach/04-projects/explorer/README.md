# explorer: the preferences types as a project

This is the finished project from [lesson 04](../README.md). It holds the
type-definitions of the file explorer's preferences from
[lesson 01](../../01-preferences-file/README.md), split into two files, and a
`constructo.toml` that makes the folder a project.

## What is in this folder

- `constructo.toml`: the project-file. It names the project `teach.explorer`
  and says that every file ending in `.types`, in this folder or below it,
  belongs to the project. It was written by `constructo project init`, with
  the name changed.
- `preferences.types`: the `Preferences` type.
- `listing.types`: the types of the options, `Symlinks`, `SortKey` and
  `Layout`, which `preferences.types` uses.
- `explorer.prefs`: a preferences file to check, the same one that lesson 01
  ends with.

## Running it

From this folder, check the preferences file against the types of the project:

```console
$ constructo check -v --project=. explorer.prefs
OK: . (project teach.explorer)
OK: ./listing.types (data-types)
OK: ./preferences.types (data-types)
OK: explorer.prefs (data-values, type-checked)
OK: checked 3 file(s) in 1 project(s)
```

Leave out `-v` and a successful check prints nothing. Leave out
`explorer.prefs` and only the types are checked.

To generate the Rust code for the types, as in lesson 02, but from the
project:

```console
$ constructo codegen --lang=rust --project=. --out-file=explorer.rs
```

## Things to try

- Check `preferences.types` on its own, without the project. It cannot find
  the types that are in `listing.types`.
- Add a third types file and use one of its types in `Preferences`. The
  project picks it up without any change to `constructo.toml`.
- Misspell `include` in `constructo.toml` and run the check again. The error
  is in the project-file, so the exit code is 2 (`echo $?` shows it).
