# 0059 - A value has accessors for changing it untyped, 2026-11-29

## Issue

Lesson 03a of the tutorial changes a preferences file without generated code: it parses the file into a tree of
`Value`s, adds to or takes from the list of bookmarks, and writes the tree back. The accessors of decision 58 only
look, so to get at the list as something it could change, the lesson had to `match` on `ValueKind::Tagged`, then on
`Some(TaggedBody::Record(..))`, search the members, and `match` again on the array: the unpacking that decision 58
removed for reading.

Worse, the obvious way to write that unpacking does not compile. An error such as `codec::expected("an array",
value)` must look at the value, and in a function that returns a mutable reference into the same value, Rust does not
allow that in the branch where the reference was not found. The lesson's workaround was to check everything with the
read-only accessors first, and then walk the same path again mutably, with `unreachable!` where the checks had already
ruled a branch out. That is a lot to ask of every untyped writer, and too much for a lesson.

## Decision

`Value` has `_mut` twins of the two accessors that lead to something a writer changes:

- `require_field_mut(name) -> Result<&mut Value, codec::Error>`, the value of the first member with that name, to
  replace or change.
- `as_array_mut() -> Result<&mut Vec<Value>, codec::Error>`, the elements of an array, tagged or not, to change, add
  to or take from. It gives the `Vec` and not a slice, since adding and taking away are the point.

Each checks with its read-only twin first, so its errors are exactly those of `require_field` and `as_array`, and
only then borrows mutably. The borrow problem is solved once, in the runtime.

With them, the lesson reaches the list in one line:

```rs
let bookmarks = prefs.require_field_mut("bookmarks")?.as_array_mut()?;
```

## Consequences

- There is no `field_mut`, `members_mut` or `as_str_mut`. A writer that needs them has the `match`; they can be
  added as a need for them shows up, by the same pattern.
- A built value, such as `codec::string(folder)`, is at line 1, col 1, so a tree that has been changed has positions
  that do not all point into the text it came from. That does not matter for writing, which ignores positions, but
  an error at a built value points at the start of the file.
- The accessors are an addition to the API, and break nothing, so they come in a patch version, as decision 58's did.
  Lesson 03a depends on that version.
