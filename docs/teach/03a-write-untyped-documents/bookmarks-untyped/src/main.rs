// Adds a bookmark to, or removes one from, the preferences of lesson 01,
// without any type-definitions. It parses the file into a generic tree of
// values, changes the bookmarks in the tree, and writes the tree back.

use constructo_runtime::codec::{expected, parse_one, string, write_text, Error};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = || {
        eprintln!("Usage: bookmarks-untyped FILE (add|remove) FOLDER");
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

    // The parser only knows the syntax: it hands back a tree of values.
    let mut prefs = parse_one(&text)?;

    // We expect `Preferences { ... }`, so we must check the tag and the body.
    if prefs.tag() != Some("Preferences") || prefs.members().is_none() {
        return Err(expected("Preferences { ... }", &prefs));
    }

    // Find the bookmarks in the tree, as something we can change, and check
    // that each of them is a string.
    let bookmarks = prefs.require_field_mut("bookmarks")?.as_array_mut()?;
    for bookmark in bookmarks.iter() {
        bookmark.as_str()?;
    }

    // Change them. Each bookmark is a value, so we compare it as a string, and
    // make a value from the folder to add it.
    if add {
        if !bookmarks.iter().any(|b| b.as_str().ok() == Some(folder)) {
            bookmarks.push(string(folder));
        }
    } else {
        bookmarks.retain(|b| b.as_str().ok() != Some(folder));
    }

    // Write the whole tree back as Constructo text.
    let text = write_text(std::slice::from_ref(&prefs));
    std::fs::write(path, text).map_err(|e| Error::new(e.to_string()))?;
    Ok(())
}
