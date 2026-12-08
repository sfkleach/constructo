# Lesson 04a: Playing the Game

## Overview

In [lesson 04](../04-projects/README.md) we described a guessing game as a
project, wrote a small quiz and checked it. In this side-quest we learn how to
read it in to play it. We write a Rust program that reads a quiz file, asks its
questions one at a time, and follows the tree down to a guess:

```console
$ cargo run -q -- quiz.values
Think of something, and I will try to guess it.
Is it alive? (yes/no) yes
Does it bark? (yes/no) yes
Is it a dog? (yes/no) yes
I guessed it! alex taught me that on 2026-11-03.
```

The program only reads the quiz. It does not learn new things or count the
replies, which would mean changing the file.

## Setting up the program

We start a new Rust program, `play-quiz`, as in lesson 02:

```console
$ cargo new play-quiz
$ cd play-quiz
$ cargo add constructo-runtime@0.2.0
```

Copy `constructo.toml`, `quiz.types`, `submissions.types` and `quiz.values`
from lesson 04's [quiz folder](../04-projects/quiz/README.md) into
`play-quiz`. The folder is now both a Rust program and a Constructo project:
`Cargo.toml` is for `cargo`, `constructo.toml` is for `constructo`, and they do
not get in each other's way.

Then generate the code from the project:

```console
$ constructo codegen --lang=rust --project=. --out-file=src/quiz.rs
```

You can follow along in the [complete study project](play-quiz/README.md) as
an alternative.

## What the generated code gives us

The types of both files are in `src/quiz.rs`. These are the ones we need:

```rs
pub enum Node {
    Question(self::Question),
    Answer(self::Answer),
}

pub struct Question {
    pub text: String,
    pub yes: Box<self::Node>,
    pub no: Box<self::Node>,
    // ...
}

pub struct Answer {
    pub thing: String,
    pub submitted: self::Submission,
}
```

(The generated code writes `String` and `Box` with their full paths.)

A `Node` is a Rust `enum`, so a `match` on it has two cases, and the compiler
will not let us forget either of them.

## Reading the quiz

At the top of `src/main.rs` we bring in the generated code and what we need
from elsewhere:

```rs
// The generated code must not be edited, so `cargo fmt` is told to leave it
// alone.
#[rustfmt::skip]
mod quiz;

use constructo_runtime::codec::Error;
use quiz::Node;
use std::io::{BufRead, Write};
use std::process::ExitCode;
```

Reading the whole tree takes two lines:

```rs
fn load(path: &str) -> Result<Node, Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(e.to_string()))?;

    // The codec knows the types, so it hands back a whole tree, or an error.
    quiz::codec().read(&text)
}
```

The result type, `Node`, tells the codec what to read. Every question and
answer is checked as it is read, so once we have a tree we know that every
branch of it ends in a guess. The game cannot get half way down and find a
question with no `no`.

## Asking a question

Every step of the game asks the player for a yes or a no, so we write that
once:

```rs
// Asks a question until the reply is yes or no. The result is `None` if there
// are no more replies to read.
fn ask(question: &str, input: &mut impl BufRead) -> Option<bool> {
    loop {
        print!("{question} (yes/no) ");
        // The prompt has no new line, so it must be flushed to be seen.
        std::io::stdout().flush().ok()?;

        let mut reply = String::new();
        if input.read_line(&mut reply).ok()? == 0 {
            println!();
            return None;
        }
        match reply.trim().to_lowercase().as_str() {
            "y" | "yes" => return Some(true),
            "n" | "no" => return Some(false),
            _ => println!("Please reply yes or no."),
        }
    }
}
```

`read_line` reads nothing at all, not even a new line, when the input has
ended, for example because the player pressed Ctrl-D. Without that check the
program would ask the same question for ever.

## Walking the tree

The game starts at the top of the tree. At a `Question` it moves to one of the
two branches, and at an `Answer` it makes its guess and stops:

```rs
// Plays one round, starting at the top of the tree. The result is `None` if
// the player's replies run out before the round is over.
fn play(tree: &Node, input: &mut impl BufRead) -> Option<()> {
    let mut node = tree;
    loop {
        match node {
            Node::Question(question) => {
                node = if ask(&question.text, input)? {
                    &question.yes
                } else {
                    &question.no
                };
            }
            Node::Answer(answer) => {
                if ask(&format!("Is it {}?", answer.thing), input)? {
                    let submitted = &answer.submitted;
                    println!(
                        "I guessed it! {} taught me that on {}.",
                        submitted.by, submitted.on
                    );
                } else {
                    println!("You win: I do not know what it is.");
                }
                return Some(());
            }
        }
    }
}
```

`node` is a reference that we move down the tree, so nothing is copied.
`question.yes` is a `Box<Node>`, but Rust lets us use `&question.yes` where a
`&Node` is wanted, so the box needs no special care.

`submitted.on` is a date, not a string. It prints the way it is written in the
quiz file, without the `Date@` and the quotes.

## Putting it together

`main` takes the name of the quiz file, loads it and plays one round:

```rs
fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("Usage: play-quiz FILE");
        return ExitCode::FAILURE;
    };
    let tree = match load(&path) {
        Ok(tree) => tree,
        Err(error) => {
            // Report the error in the same form as `constructo check` does.
            match error.pos() {
                Some(pos) => eprintln!("ERROR: {} ({path}, {pos})", error.message()),
                None => eprintln!("ERROR: {} ({path})", error.message()),
            }
            return ExitCode::FAILURE;
        }
    };

    println!("Think of something, and I will try to guess it.");
    let mut input = std::io::stdin().lock();
    match play(&tree, &mut input) {
        Some(()) => ExitCode::SUCCESS,
        None => {
            eprintln!("The game stopped before I could finish.");
            ExitCode::FAILURE
        }
    }
}
```

## A broken quiz

The quiz is checked before the first question is asked. Copy `quiz.values` to
`bad.values`, change one of the dates to `Date@"2026-02-30"`, and try to play
it:

```console
$ cargo run -q -- bad.values
ERROR: Invalid Date (bad.values, line 8, col 53)
```

The line and column depend on which date you changed. The player never sees a
quiz that is only partly right.

## Things to try

- Add a question to `quiz.values` that tells a cabbage from a cat, and play
  again. The program does not need to change, because the questions are data,
  not code.
- Offer to play another round after each one. Does the quiz need to be loaded
  again?
- When the player wins, print the questions that led to the wrong guess, with
  the reply to each.
- After each question, print how many others have answered it the same way,
  using its `tally`.
- Add a third constructor to `Node` in `quiz.types`, such as
  `GiveUp {}`, and generate the code again. What does `cargo build` say about
  `play`?
