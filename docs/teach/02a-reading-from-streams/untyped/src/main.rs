// Reads a never-ending stream of `Bool?` values from the standard input,
// without any type-definitions, and handles each one as soon as it arrives,
// keeping a running tally. Every check on the shape of the data is ours to
// write.

use constructo_runtime::ast::Value;
use constructo_runtime::codec::{Error, Reader};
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
    // The reader keeps hold of the standard input, and of where it has got to
    // in it, between one value and the next.
    let mut input = Reader::new(std::io::stdin().lock());

    let (mut yes, mut no, mut unknown) = (0, 0, 0);

    // Each `read` waits for the next value and hands it back as soon as its
    // `;` has arrived. It gives `None` when the input has ended.
    while let Some(value) = input.read()? {
        let word = match as_answer(&value)? {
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

/// A `Bool?`, which is `Some(true)`, `Some(false)` or `null`. `as_option` accepts `null` and `None` for `None`, and
/// `Some` with exactly one value, which `as_bool` then checks is `true` or `false`.
fn as_answer(value: &Value) -> Result<Option<bool>, Error> {
    value.as_option()?.map(Value::as_bool).transpose()
}
