# quiz: the types of a guessing game, as a project

This is the finished project from [lesson 04](../README.md). It holds the
type-definitions of a guessing game in the style of "animal, vegetable or
mineral", split into two files, and a `constructo.toml` that makes the folder
a project.

## What is in this folder

- `constructo.toml`: the project-file. It names the project `teach.quiz` and
  says that every file ending in `.types`, in this folder or below it, belongs
  to the project. It was written by `constructo project init`, with the name
  changed.
- `quiz.types`: the types of the game. A `Node` is a `Question`, which leads to
  another `Node` for each reply, or an `Answer`, which is a guess. A question
  also has a `Tally` of its replies and a list of `Alternative` questions.
- `submissions.types`: who added something to the quiz, and when, as a
  `Submission` with a `Date`. It knows nothing of the quiz, which uses it.
- `quiz.values`: a small quiz to check, which can guess three things.

## Running it

From this folder, check the quiz against the types of the project:

```console
$ constructo check -v --project=. quiz.values
OK: . (project teach.quiz)
OK: ./quiz.types (data-types)
OK: ./submissions.types (data-types)
OK: quiz.values (data-values, type-checked)
OK: checked 3 file(s) in 1 project(s)
```

Leave out `-v` and a successful check prints nothing. Leave out `quiz.values`
and only the types are checked.

To generate the Rust code for the types, as in lesson 02, but from the
project:

```console
$ constructo codegen --lang=rust --project=. --out-file=quiz.rs
```

## Things to try

- Check `quiz.types` on its own, without the project. It cannot find
  `Submission`, which is in `submissions.types`. Then check
  `submissions.types` on its own, which works, since it needs nothing from the
  quiz.
- Teach the quiz something new: replace `a cabbage` with a question that tells
  a cabbage from a cat, with an answer for each. Check it again.
- Misspell `include` in `constructo.toml` and run the check again. The error
  is in the project-file, so the exit code is 2 (`echo $?` shows it).
