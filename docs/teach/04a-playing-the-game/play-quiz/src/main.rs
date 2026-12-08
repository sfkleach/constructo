// Plays the guessing game of lesson 04. It reads a quiz file with the code that
// `constructo codegen` writes from the project, and follows the tree of
// questions, one reply at a time, until it reaches a guess.

// The generated code must not be edited, so `cargo fmt` is told to leave it
// alone.
#[rustfmt::skip]
mod quiz;

use constructo_runtime::codec::Error;
use quiz::Node;
use std::io::{BufRead, Write};
use std::process::ExitCode;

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

fn load(path: &str) -> Result<Node, Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(e.to_string()))?;

    // The codec knows the types, so it hands back a whole tree, or an error.
    quiz::codec().read(&text)
}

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
