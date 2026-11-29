// Reads the preferences of lesson 01 with the code that `constructo codegen`
// writes from `explorer.types`, and prints what it finds. The generated codec
// does all the checking, against the types.

// The generated code must not be edited, so `cargo fmt` is told to leave it
// alone.
#[rustfmt::skip]
mod explorer;

use constructo_runtime::codec::Error;
use explorer::Preferences;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("Usage: read-prefs-typed FILE");
        return ExitCode::FAILURE;
    };
    match read_preferences(&path) {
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

fn read_preferences(path: &str) -> Result<(), Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(e.to_string()))?;

    // The codec knows the types, so it hands back a `Preferences`, or an error.
    let prefs: Preferences = explorer::codec().read(&text)?;

    println!("Show hidden files: {}", prefs.show_hidden);
    println!("Symbolic links:    {:?}", prefs.symlinks);
    println!("Sort by:           {:?}", prefs.sort_by);
    println!("Folders first:     {}", prefs.folders_first);
    println!("Layout:            {:?}", prefs.layout);
    println!("Start folder:      {}", prefs.start_folder);
    println!("Bookmarks:");
    for bookmark in &prefs.bookmarks {
        println!("  - {bookmark}");
    }
    Ok(())
}
