# Update the lessons when optional fields are released

The lessons teach version 0.4.0. Optional fields
([decision 72](../../../decisions/0072-a-part-of-a-constructor-is-mandatory-unless-it-is-marked-optional.md)) are in the
version after that, and the lessons need the changes below once it is released, all of them together.

No lesson needs a change to its types, its values or its hand-written code. This was checked on 2026-12-30: the `check`
and `query` commands in the lessons gave the same output as 0.4.0, and every Rust program built and ran with the new
runtime once its generated code had been made again.

## Changes

- **Generated code.** Run `constructo codegen` again for the typed programs of lessons 02 and 02a, for `bookmarks` in
  lesson 03 and for `play-quiz` in lesson 04a. The code that 0.4.0 generated does not compile with the new runtime.
- **Version numbers.** Change `0.4.0` to the new version in the `Cargo.toml` and `Cargo.lock` files, in the
  `cargo add constructo-runtime@0.4.0` commands, and in the output of `constructo --version` in lesson 00. Someone who
  installs the new `constructo` but adds the old runtime gets code that does not compile.
- **Lesson 05a.** The section on the types says "In a Constructo record every field is written", in contrast to JSON
  Schema, where `branch` can be left out. That will no longer be true, as `branch?: Option<String>` lets it be left out.
  Reword the paragraph, and consider using `branch?:` in the example, which is closer to the schema.
