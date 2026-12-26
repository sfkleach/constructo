# Lesson 04: Projects

## Objective: keep several types files together

So far all of our types have lived in one file, and every command has named
it:

```console
$ constructo check explorer.types explorer.prefs
```

That is fine for a handful of small types. But type-definitions grow, and as
they grow it makes sense to split them into several files, just as you would
split a program into several modules. Once there is more than one file, every
command has to name all of them, in every place you run it, and forgetting one
is an easy mistake to make.

A _project_ fixes that. It is a folder with a file called `constructo.toml`
in it, which gives the project a name and says which files in the folder hold
its types. From then on a command only has to name the folder.

In this lesson we leave the file explorer behind for an example whose types
fall naturally into two files. We make the two files into a project, and use
the project to check a data file and to generate code. Projects can also
import other projects, but we leave that for a later lesson: this one is
entirely self-contained.

## Our new example: a guessing game

You may know the old guessing game "animal, vegetable or mineral". One player
thinks of a thing, and the other asks questions that can be answered yes or
no until they can make a guess. We are going to describe a computer version of
it, which keeps its questions in a file.

The questions form a _tree_. The first question is at the top, and each answer,
yes or no, leads either to another question or to a guess:

```
Is it alive?
├── yes: Does it bark?
│        ├── yes: a dog
│        └── no:  a cabbage
└── no:  a pebble
```

The game learns as it goes. When its guess is wrong, it asks the player what
they were thinking of, and for a question that tells that thing apart from its
guess, and it adds them to the tree. So many people add to the same tree over
time, and we want to keep some records about each part of it:

- Who submitted each question and each answer, and on what date.
- How many times each question has been answered yes, and how many times no.
- Other questions that people have proposed in place of a question, in case
  they turn out to be better.

## Two kinds of type

Some of these types are about the game: the tree, its questions and answers,
the tallies and the proposals. Others are not about the game at all: who
submitted something, and when, are things you might want to record about
almost anything. So we put them in two files.

The first, `quiz.types`, is about the game:

```
// The quiz is a tree. Each question leads to another node for each reply, and
// the leaves are the answers that the quiz can guess. The types of who added
// what, and when, are in submissions.types.
enum Node =
    Question {
        text: String,
        yes: Node,
        no: Node,
        submitted: Submission,
        tally: Tally,
        alternatives: [Alternative],
    },
    Answer {
        thing: String,
        submitted: Submission,
    };

// How many times a question has been answered each way.
enum Tally = Tally { answered_yes: Nat, answered_no: Nat };

// A question that someone has proposed in place of the one in the quiz.
enum Alternative = Alternative { text: String, submitted: Submission };
```

A `Node` of the tree is either a `Question` or an `Answer`. Notice that a
`Question` has two fields, `yes` and `no`, that are themselves of the type
`Node`. A type that contains itself like this is called _recursive_, and it is
what lets one question lead to another, as deep as the tree needs to go. The
tree ends at the `Answer`s, which contain no `Node`.

The second file, `submissions.types`, is about record-keeping:

```
// Who added something, and when. Nothing here is about the quiz.
enum Submission = Submission { by: String, on: Date };
```

`Date` is one of Constructo's basic types, like `String` and `Nat`, so it
needs no declaration. A date is written with its type in front, as
`Date@"2026-11-03"`, and `constructo` checks that it is a real day: it reports
`Date@"2026-02-30"` as `Invalid Date`. We could have used a plain string such
as `"2026-11-03"`, but then nothing would stop someone writing
`"next Tuesday"`. There are basic types for times as well: `TimeOfDay`,
`DateTime`, and `OffsetDateTime` for a date and time with an offset from UTC.

The two files depend on each other in one direction only. `quiz.types` uses
`Submission` three times, but `submissions.types` knows nothing of the quiz,
and makes sense on its own. That is a good sign that the split is in the right
place, and it means that `submissions.types` could one day be used for other
things than the quiz.

## A quiz to check

Here is the small tree from above as a Constructo file, `quiz.values`:

```
// A small quiz, which can guess three things.
Question {
    text: "Is it alive?",
    yes: Question {
        text: "Does it bark?",
        yes: Answer {
            thing: "a dog",
            submitted: Submission { by: "alex", on: Date@"2026-11-03" },
        },
        no: Answer {
            thing: "a cabbage",
            submitted: Submission { by: "sam", on: Date@"2026-11-17" },
        },
        submitted: Submission { by: "sam", on: Date@"2026-11-17" },
        tally: Tally { answered_yes: 4, answered_no: 8 },
        alternatives: [],
    },
    no: Answer {
        thing: "a pebble",
        submitted: Submission { by: "alex", on: Date@"2026-11-03" },
    },
    submitted: Submission { by: "alex", on: Date@"2026-11-03" },
    tally: Tally { answered_yes: 12, answered_no: 5 },
    alternatives: [
        Alternative {
            text: "Is it an animal?",
            submitted: Submission { by: "kim", on: Date@"2026-11-20" },
        },
    ],
};
```

Even three guesses make quite a long file, which is one reason to want the
computer to check it for us. Make a folder called `quiz`, and save the two
types files and `quiz.values` in it.

Now try to check the quiz against `quiz.types` alone:

```console
$ constructo check quiz.types quiz.values
ERROR: Unknown type Submission (quiz.types, line 9, col 20)
ERROR: Unknown type Submission (quiz.types, line 15, col 20)
ERROR: Unknown type Submission (quiz.types, line 22, col 59)
```

In lesson 01 we saw that the order of the definitions in a file does not
matter. In the same way, it does not matter which file a definition is in, as
long as Constructo is given both files. Here it was given only one, so it
cannot find `Submission`. With both, all is well:

```console
$ constructo check quiz.types submissions.types quiz.values
```

That works, but it is the long command that a project will save us from. On
the other hand, `submissions.types` is fine on its own, since it uses nothing
from the quiz:

```console
$ constructo check submissions.types
```

## Making the project

Inside the `quiz` folder, ask `constructo` to write a project-file:

```console
$ constructo project init
Wrote ./constructo.toml for the project example.quiz; change the name to the one that the project should have
```

Here is the part of `constructo.toml` that matters to us. The rest is a
commented-out example of an import, which we do not need:

```toml
[project]
# The full name of the project: two or more parts, separated by dots.
name = "example.quiz"
# The files that belong to the project, as glob patterns in the folder of the project.
include = ["**/*.types"]
exclude = []
```

It is a [TOML](https://toml.io) file with one table, `[project]`, and three
settings.

**`name`** is the name of the project. The tool made one up from the name of
the folder, and asks us to change it. A project name has two or more parts
separated by dots, like the name of a Java package or a reversed domain name,
such as `com.example.shapes`. The dots are required, so `quiz` on its own will
not do. Ours is a teaching project, so change the name to `teach.quiz`:

```toml
name = "teach.quiz"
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
$ constructo check --project=. quiz.values
```

As usual, no news is good news. To see what was checked, add `-v`:

```console
$ constructo check -v --project=. quiz.values
OK: . (project teach.quiz)
OK: ./quiz.types (data-types)
OK: ./submissions.types (data-types)
OK: quiz.values (data-values, type-checked)
OK: checked 3 file(s) in 1 project(s)
```

The types files of the project come first, in order of their names, and then
the files named on the command line. You can also check the types on their
own, by leaving out the quiz:

```console
$ constructo check --project=.
```

The folder does not have to be the current one. From the folder above, the
same check is:

```console
$ constructo check --project=quiz quiz/quiz.values
```

## Leaving files out

Suppose that we kept the first draft of `submissions.types`, from before we
had decided how to write dates, in a folder called `old`:

```console
$ mkdir old
$ echo 'enum Submission = Submission { by: String, on: String };' > old/submissions.types
```

The pattern `**/*.types` finds it, so the project now defines `Submission`
twice:

```console
$ constructo check --project=. quiz.values
ERROR: Duplicate type Submission (./submissions.types, line 2, col 6); first declared at ./old/submissions.types, line 1, col 6
ERROR: Duplicate constructor Submission (./submissions.types, line 2, col 19); first declared at ./old/submissions.types, line 1, col 19
```

This is what `exclude` is for. Change it to leave out everything in `old`:

```toml
exclude = ["old/**"]
```

and the project is back to its two files:

```console
$ constructo check -v --project=. quiz.values
OK: . (project teach.quiz)
OK: ./quiz.types (data-types)
OK: ./submissions.types (data-types)
OK: quiz.values (data-values, type-checked)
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
$ constructo check --project=. quiz.values
ERROR: unknown field `includes`, expected one of `name`, `include`, `exclude` (./constructo.toml, line 5, col 1)
```

and nor is a name without a dot:

```console
$ constructo check --project=. quiz.values
ERROR: Invalid project name "quiz": a project name needs a dot, as in "com.example", to tell it from a group name (./constructo.toml, line 3, col 8)
```

A problem with the project-file stops `constructo` before it reads any types,
and it finishes with the exit code 2 rather than 1. That tells a script that
the project itself was wrong, rather than the files it was checking.

## Generating code from a project

`constructo codegen` accepts `--project` too. In lesson 02 we generated the
Rust code for the types of one file. With a project, the code for all of its
types comes from:

```console
$ constructo codegen --lang=rust --project=. --out-file=src/quiz.rs
```

`--out-file` writes the file directly, and writes nothing at all if there is
an error. The first lines of the generated code say where it came from, and
the least version of `constructo-runtime` that it needs:

```rust
//! Generated by constructo codegen from the project teach.quiz. Do not edit.
//! It needs the crate constructo-runtime, at least version 0.3.0.
```

All the types of the project end up in the one Rust file: the split into two
files is for the people who read and write the types, and the program does not
see it. Look for `Question` in the generated code, and you will find that its
`yes` and `no` fields are a `Box<Node>`. Rust needs to know how big a value is,
and a `Node` that contained two `Node`s directly would be infinitely big, so
the generated code puts them in a box, which holds the value elsewhere.

## Things to try

- Add a third types file, `players.types`, with
  `enum Player = Player { name: String, joined: Date };`. The project picks it
  up without any change to `constructo.toml`. Then change `by: String` in
  `Submission` to `by: Player`, so that `submissions.types` depends on
  `players.types`, and see what `quiz.values` needs.
- Put a data-value in a file that ends in `.types`, for example by copying
  `quiz.values` to `oops.types`. The project includes it as a types file,
  and `constructo` says so:
  `ERROR: The project includes this file as a types file but it holds data-values (./oops.types, line 1, col 1)`.
- Run `constructo project init` a second time. It sees that there is already a
  `constructo.toml` and leaves it alone.
- Move `submissions.types` into a folder called `common`. Does the project
  still check? What happens if you change `include` to `["*.types"]`?

The [finished project](quiz/README.md) is in this lesson's folder.

If you would like to play the game, there is a "side-quest" lesson for that:
[playing the game](../04a-playing-the-game/README.md). Another side-quest,
[querying recursive data](../04b-querying-recursive-data/README.md), searches
the quiz from the terminal.
