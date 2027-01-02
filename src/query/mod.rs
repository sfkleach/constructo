//! Queries: Rust-like expressions over `#values`, the lazy stream of the input values, which extract data and
//! transform it. See `docs/decisions/0044-queries-are-rust-like-expressions-over-a-stream-of-values.md` and the task,
//! `docs/tasks/done/2026-11-15-query-subcommand/query-subcommand.md`, which settles the details.

pub mod typed_check;
pub mod types;

pub use constructo_runtime::query::constructor_names;
pub use constructo_runtime::query::{check, eval, lexer, number, parser, syntax};
use constructo_runtime::query::{free_names_are_consts, show_names, temporal, visit_names};
pub(crate) use constructo_runtime::query::{where_expr, where_names, where_resolved};

use crate::ast::{EnumDecl, Value, Variant, WhereClause};
use crate::diagnostics::Diagnostic;
use crate::diagnostics::Pos;
use crate::parser::parse_file;
use crate::parser::Experimental;
use crate::parser::Parsed;
use crate::syntax_diagnostic;
use crate::Source;
use eval::{eval, Env, Failure, Item, Stream, Val};
use std::rc::Rc;
use syntax::Expr;

pub(crate) use eval::where_check::{Unproven, Validator};
pub use eval::Failure as QueryFailure;
pub use eval::{with_walk_factor, DEFAULT_WALK_FACTOR};
pub(crate) use types::Unbuilt;

/// Reads a query and checks what it fixes, before any data is read. In a typed query, a name that no pattern binds is
/// a const of the types.
pub fn prepare(text: &str, typed: bool) -> Result<Expr, Diagnostic> {
    check(parser::parse_query(text)?, typed)
}

/// Checks a query that has been read, once it is known whether it is typed, as `prepare` does.
pub fn check(mut expr: Expr, typed: bool) -> Result<Expr, Diagnostic> {
    if typed {
        free_names_are_consts(&mut expr, &mut Vec::new());
    }
    check::check_query(&expr, typed)?;
    Ok(expr)
}

/// Checks the `where` of a constructor, whose names have been resolved, against the declarations of the types. A
/// diagnostic has the position in the types file, and its name is for the caller to give.
pub(crate) fn check_where(
    clause: &WhereClause,
    decl: &EnumDecl,
    variant: &Variant,
    types: &types::Types,
) -> Result<(), Diagnostic> {
    let expr = where_resolved(clause, variant)?;
    check::check_where(&expr, where_names(variant))?;
    for (name, pos) in constructor_names(&expr) {
        let unknown = if crate::convert::is_const_name(&name) {
            types.constant(&name).is_none().then(|| {
                format!(
                    "{} is not bound by any pattern, nor a field, a parameter or a const of the types",
                    name
                )
            })
        } else {
            types
                .ctor(&name)
                .is_none()
                .then(|| format!("Unknown constructor {}", name))
        };
        if let Some(message) = unknown {
            return Err(Diagnostic::new(parser::QUERY_NAME, pos, message));
        }
    }
    typed_check::check_where(&expr, types, decl, variant)
}

/// The values of the sources, in order, as a lazy stream. Each source is only read, and parsed, when the stream
/// reaches it, so that `#values.take(1)` stops reading early. A source is given by a function, so that reading it is
/// also left until it is needed; its error is a message about how the input is found.
pub fn stream_of(
    sources: impl Iterator<Item = Box<dyn FnOnce() -> Result<Source, String>>> + 'static,
    experimental: Experimental,
) -> Stream {
    let mut sources = sources;
    let mut current: std::vec::IntoIter<Value> = Vec::new().into_iter();
    let mut src: Rc<str> = Rc::from("");
    let mut file = 0;
    let mut next_file = 0;
    let mut failed = false;
    Box::new(std::iter::from_fn(move || loop {
        if failed {
            return None;
        }
        if let Some(value) = current.next() {
            return Some(Ok(Item {
                value,
                src: src.clone(),
                lit: false,
                ty: None,
                file,
                parts: None,
            }));
        }
        let read = sources.next()?;
        let source = match read() {
            Ok(source) => source,
            Err(message) => {
                failed = true;
                return Some(Err(Failure::Input(message)));
            }
        };
        match values_in(&source, experimental) {
            Ok(values) => {
                src = Rc::from(source.name.as_str());
                current = values.into_iter();
                file = next_file;
                next_file += 1;
            }
            Err(diagnostic) => {
                failed = true;
                return Some(Err(Failure::Error(diagnostic)));
            }
        }
    }))
}

/// The values of a source. A syntax error is an error, and so is a types file, which an untyped query is not given: a
/// query with types files is typed, and reads them first. A file with nothing in it, which the parser takes for a types
/// file, has no values.
fn values_in(source: &Source, experimental: Experimental) -> Result<Vec<Value>, Diagnostic> {
    match parse_file(&source.text, experimental).1 {
        Err(e) => Err(syntax_diagnostic(source, e)),
        Ok(Parsed::Types(file)) if file.enums.is_empty() && file.consts.is_empty() => Ok(Vec::new()),
        Ok(Parsed::Types(_)) => {
            let message = format!(
                "{} is a types file, which must come before the values files",
                source.name
            );
            Err(Diagnostic::new(&source.name, Pos { line: 1, col: 1 }, message))
        }
        Ok(Parsed::Values(found)) => Ok(found),
    }
}

/// Runs a query that `prepare` accepted over a stream of values, passing each value of the result to `out` as it is
/// made: each item if the result is an iterator, or the one value otherwise.
pub fn run(
    expr: &Expr,
    values: Stream,
    out: &mut dyn FnMut(&Value) -> Result<(), std::io::Error>,
) -> Result<(), RunError> {
    eval::with_typing(None, || run_items(expr, values, &mut |item: &Item| out(&item.value)))
}

fn run_items(
    expr: &Expr,
    values: Stream,
    out: &mut dyn FnMut(&Item) -> Result<(), std::io::Error>,
) -> Result<(), RunError> {
    let mut values = Some(values);
    let result = eval(expr, &Env::default(), &mut values).map_err(RunError::Failed)?;
    match result {
        Val::One(item) => out(&item).map_err(RunError::Write),
        Val::Many(stream) => {
            for item in stream {
                let item = item.map_err(RunError::Failed)?;
                out(&item).map_err(RunError::Write)?;
            }
            Ok(())
        }
    }
}

/// Why a run stopped early.
#[derive(Debug)]
pub enum RunError {
    Failed(Failure),
    /// A mistake in a typed query that the types found before the query ran on any value: exit code 2.
    Query(Diagnostic),
    Write(std::io::Error),
}

#[cfg(test)]
mod tests;

/// Runs a typed query over inputs that have been checked. The constructor names of the query are replaced by their
/// resolved names first, and each value of the result is passed to `out` with its names written as the source that it
/// is in writes them.
pub fn run_typed(
    expr: &Expr,
    inputs: types::QueryInputs,
    out: &mut dyn FnMut(&Value) -> Result<(), std::io::Error>,
) -> Result<(), RunError> {
    let mut expr = expr.clone();
    let mut resolved = inputs.names.into_iter();
    visit_names(&mut expr, &mut |name, _| {
        if let Some(next) = resolved.next() {
            *name = next;
        }
    });
    typed_check::check_typed(&expr, &inputs.types, inputs.target.as_ref()).map_err(RunError::Query)?;
    let typing = Rc::new(eval::Typing {
        types: inputs.types,
        names_source: inputs.names_source,
        const_nodes: Default::default(),
        must_tell: true,
    });
    let target = inputs.target;
    let source_names: Vec<Rc<str>> = inputs.source_names.iter().map(|n| Rc::from(n.as_str())).collect();
    let items: Vec<Item> = inputs
        .values
        .into_iter()
        .map(|(file, value, inferred)| {
            let ty = target
                .clone()
                .or(inferred)
                .unwrap_or_else(|| typing.types.type_of(&value));
            Item {
                value,
                src: source_names[file].clone(),
                lit: false,
                ty: Some(ty),
                file,
                parts: None,
            }
        })
        .collect();
    let stream: Stream = Box::new(items.into_iter().map(Ok));
    let write = inputs.write;
    eval::with_typing(Some(typing), || {
        run_items(&expr, stream, &mut |item: &Item| {
            let shown = show_names(&item.value, &|name| write(item.file, name));
            out(&shown)
        })
    })
}
