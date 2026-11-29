// Adds a bookmark to, or removes one from, the preferences of lesson 01. It
// reads the file with the code that `constructo codegen` writes from
// `explorer.types`, changes the bookmarks, and writes the file back.

// The generated code must not be edited, so `cargo fmt` is told to leave it
// alone.
#[rustfmt::skip]
mod explorer;

use constructo_runtime::codec::Error;
use explorer::Preferences;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = || {
        eprintln!("Usage: bookmarks FILE (add|remove) FOLDER");
        ExitCode::FAILURE
    };
    let [path, command, folder] = args.as_slice() else {
        return usage();
    };
    let add = match command.as_str() {
        "add" => true,
        "remove" => false,
        _ => return usage(),
    };
    match edit_bookmarks(path, add, folder) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Report the error in the same form as `constructo check` does.
            match error.pos() {
                Some(pos) => eprintln!("ERROR: {} ({path}, {pos})", error.message()),
                None => eprintln!("ERROR: {} ({path})", error.message()),
            }
            ExitCode::FAILURE
        }
    }
}

fn edit_bookmarks(path: &str, add: bool, folder: &str) -> Result<(), Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(e.to_string()))?;

    // Read the preferences, exactly as in lesson 02.
    let codec = explorer::codec();
    let mut prefs: Preferences = codec.read(&text)?;

    // Change them. They are an ordinary Rust struct, so this is ordinary Rust.
    if add {
        if !prefs.bookmarks.iter().any(|b| b == folder) {
            prefs.bookmarks.push(folder.to_string());
        }
    } else {
        prefs.bookmarks.retain(|b| b != folder);
    }

    // Write them back as Constructo text.
    let text = codec.write(&prefs)?;
    std::fs::write(path, text).map_err(|e| Error::new(e.to_string()))?;
    Ok(())
}
