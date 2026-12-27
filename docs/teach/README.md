# TEACH: learning Constructo by doing

The TEACH files are short, hands-on tutorials. Each one is meant to be read with
a terminal open beside it: you type the commands, look at what comes back, and
change things to see what happens. They are not the place to look up the exact
rules; the [specs](../specs/) and the [design decisions](../decisions/) are the
reference.

## The main questline

The numbered lessons build on each other, so read them in order. Each lesson
lives in its own folder, together with the example files it uses.

0. [Getting started](00-getting-started/README.md): install `cargo` and the
   `constructo` tool on your computer.
1. [Preferences files](01-preferences-file/README.md): describe the settings
   of a file explorer as types, write a preferences file that matches them, and
   check it with `constructo check`.
2. [Reading Constructo files](02-reading-constructo-files/README.md): read the
   preferences file into a Rust program, first without the type-definitions
   and then with them, and compare the two approaches.
3. [Writing Constructo files](03-writing-constructo-files/README.md): read the
   preferences file, change its bookmarks and write it back, and see what a
   round-trip keeps and what it loses.
4. [Projects](04-projects/README.md): describe a guessing game whose types
   fall into two files, and make them into a project, so that a command only
   has to name the folder.
5. [Where clauses](05-where-clauses/README.md): keep a record of book loans, and
   state rules that the values must satisfy, such as a return that is not before
   the loan.

## Conventions in the lessons

- A line starting with `$` is something you type. Lines without it are what the
  tool prints.
- Commands are run from inside the lesson's folder, unless the lesson says
  otherwise.
