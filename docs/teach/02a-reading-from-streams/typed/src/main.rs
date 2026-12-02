// Reads a never-ending stream of `Bool?` values from the standard input, and
// handles each one as soon as it arrives, keeping a running tally. Nothing
// assumes that the input ends: the program stops when it does, but it does not
// wait for it.

// The generated code must not be edited, so `cargo fmt` is told to leave it
// alone.
#[rustfmt::skip]
mod answers;

use constructo_runtime::codec::Error;
use std::process::ExitCode;

fn main() -> ExitCode {
    match read_answers() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Report the error in the same form as `constructo check` does.
            match error.pos() {
                Some(pos) => eprintln!("ERROR: {} (<stdin>, {pos})", error.message()),
                None => eprintln!("ERROR: {} (<stdin>)", error.message()),
            }
            ExitCode::FAILURE
        }
    }
}

fn read_answers() -> Result<(), Error> {
    let codec = answers::codec();

    // The reader keeps hold of the standard input, and of where it has got to
    // in it, between one value and the next.
    let mut input = codec.reader(std::io::stdin().lock());

    let (mut yes, mut no, mut unknown) = (0, 0, 0);

    // Each `read` waits for the next value and hands it back as soon as its
    // `;` has arrived. It gives `None` when the input has ended.
    while let Some(answer) = input.read::<Option<bool>>()? {
        let word = match answer {
            Some(true) => {
                yes += 1;
                "yes"
            }
            Some(false) => {
                no += 1;
                "no"
            }
            None => {
                unknown += 1;
                "unknown"
            }
        };
        println!("{word:<8} (yes {yes}, no {no}, unknown {unknown})");
    }

    // The input has ended, which for a pipe means that the program writing to
    // it has finished.
    println!("End of input after {} answers.", yes + no + unknown);
    Ok(())
}
