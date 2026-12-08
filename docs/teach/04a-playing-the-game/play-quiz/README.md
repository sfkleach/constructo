# play-quiz: playing the guessing game

This is the finished program from [lesson 04a](../README.md). It reads a quiz
file, asks its questions one at a time, and follows the tree of replies down to
a guess. It plays one round and does not change the file.

## What is in this folder

- `Cargo.toml`: the description of the Rust program. Its one dependency is
  `constructo-runtime`, which the generated code needs.
- `constructo.toml`, `quiz.types` and `submissions.types`: the project
  `teach.quiz` from [lesson 04](../../04-projects/quiz/README.md).
- `quiz.values`: the small quiz from lesson 04.
- `src/quiz.rs`: the code that `constructo codegen` generated from the project.
  Do not edit it.
- `src/main.rs`: the program.

## Running it

From this folder:

```console
$ cargo run -q -- quiz.values
Think of something, and I will try to guess it.
Is it alive? (yes/no) no
Is it a pebble? (yes/no) no
You win: I do not know what it is.
```

Leave out `-q` to see Cargo's own messages, which are useful the first time,
when it downloads `constructo-runtime` and compiles everything.

If you change a types file, generate the code again:

```console
$ constructo codegen --lang=rust --project=. --out-file=src/quiz.rs
```
