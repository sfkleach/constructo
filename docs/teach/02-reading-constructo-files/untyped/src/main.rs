// Reads the preferences of lesson 01 without any type-definitions, and prints
// what it finds. Every check on the shape of the data is ours to write.

use constructo_runtime::ast::{Value, ValueKind};
use constructo_runtime::codec::{expected, parse_one, Error};
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("Usage: read-prefs-untyped FILE");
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

    // The parser only knows the syntax: it hands back a tree of values.
    let prefs = parse_one(&text)?;

    // We expect `Preferences { ... }`, so we must check the tag and the body.
    if prefs.tag() != Some("Preferences") || prefs.members().is_none() {
        return Err(expected("Preferences { ... }", &prefs));
    }

    let show_hidden = prefs.require_field("show_hidden")?.as_bool()?;
    let symlinks = one_of(prefs.require_field("symlinks")?, &["Show", "Follow", "Hide"])?;
    let sort_by = one_of(prefs.require_field("sort_by")?, &["Name", "Size", "Type", "Modified"])?;
    let folders_first = prefs.require_field("folders_first")?.as_bool()?;
    let layout = one_of(prefs.require_field("layout")?, &["Icons", "List", "Columns"])?;
    let start_folder = prefs.require_field("start_folder")?.as_str()?;
    let bookmarks = prefs
        .require_field("bookmarks")?
        .as_array()?
        .iter()
        .map(Value::as_str)
        .collect::<Result<Vec<_>, _>>()?;

    println!("Show hidden files: {show_hidden}");
    println!("Symbolic links:    {symlinks}");
    println!("Sort by:           {sort_by}");
    println!("Folders first:     {folders_first}");
    println!("Layout:            {layout}");
    println!("Start folder:      {start_folder}");
    println!("Bookmarks:");
    for bookmark in bookmarks {
        println!("  - {bookmark}");
    }
    Ok(())
}

/// A tag that must be one of `choices`, such as `Follow` for the symlinks.
fn one_of<'a>(value: &'a Value, choices: &[&str]) -> Result<&'a str, Error> {
    match &value.kind {
        ValueKind::Tagged { name, body } if choices.contains(&name.as_str()) => match body {
            None => Ok(name),
            Some(_) => Err(Error::at(value.pos, format!("Constructor {name} takes no fields"))),
        },
        _ => Err(expected(&format!("one of {}", choices.join(", ")), value)),
    }
}
