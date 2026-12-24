//! Queries: Rust-like expressions over `#values`, the lazy stream of the input values, which extract data and
//! transform it. See `docs/decisions/0044-queries-are-rust-like-expressions-over-a-stream-of-values.md` and the task,
//! `docs/tasks/done/2026-11-15-query-subcommand/query-subcommand.md`, which settles the details.

pub mod check;
pub mod eval;
pub mod lexer;
pub mod number;
pub mod parser;
pub mod syntax;
mod temporal;
pub mod typed_check;
pub mod types;

use crate::ast::{EnumDecl, Value, Variant, VariantBody, WhereClause};
use crate::diagnostics::Diagnostic;
use crate::diagnostics::Pos;
use crate::parser::Experimental;
use crate::parser::Parsed;
use crate::Source;
use crate::{parse_source, syntax_diagnostic};
use eval::{eval, Env, Failure, Item, Stream, Val};
use std::rc::Rc;
use syntax::Expr;

pub(crate) use eval::where_check::Validator;
pub use eval::Failure as QueryFailure;
pub use eval::{with_walk_factor, DEFAULT_WALK_FACTOR};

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

/// Reads the expression of a `where` for the lexer of a types file, which only needs to know where it is.
pub(crate) fn read_where(chars: &[char], start: Pos) -> Result<(Pos, Pos), (Pos, String)> {
    match parser::parse_prefix(chars, start) {
        Ok((_, from, to)) => Ok((from, to)),
        // The query parser speaks of the end of a query, which here is the end of the file.
        Err(e) => Err((e.pos, e.message.replace("the end of the query", "the end of the file"))),
    }
}

/// The expression of a `where`, in which a name that is not one of the `fields` and that no pattern binds is a const.
pub(crate) fn where_expr(clause: &WhereClause, fields: Vec<String>) -> Result<Expr, Diagnostic> {
    let chars: Vec<char> = clause.text.chars().collect();
    let (mut expr, _, _) = parser::parse_prefix(&chars, clause.pos)?;
    free_names_are_consts(&mut expr, &mut { fields });
    Ok(expr)
}

/// The names that are a constructor's own in its `where`: `self`, and then the names of its fields or parameters.
pub(crate) fn where_names(variant: &Variant) -> Vec<String> {
    let mut names = vec!["self".to_string()];
    match &variant.body {
        VariantBody::Record(fields) => names.extend(fields.iter().map(|f| f.name.clone())),
        VariantBody::Tuple(parameters) => names.extend(parameters.iter().filter_map(|p| p.name.clone())),
        VariantBody::Unit | VariantBody::Array(_) => {}
    }
    names
}

/// The expression of a `where`, with the names of constructors and consts as they have been resolved.
pub(crate) fn where_resolved(clause: &WhereClause, variant: &Variant) -> Result<Expr, Diagnostic> {
    let mut expr = where_expr(clause, where_names(variant))?;
    let mut resolved = clause.names.iter();
    visit_names(&mut expr, &mut |name, _| {
        if let Some(next) = resolved.next() {
            name.clone_from(next);
        }
    });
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

/// Makes each name that no pattern binds a `Const`, except the consts of the prelude, which the query treats as values
/// of its own. A pattern always binds a lower-case name, so a const is never compared in a pattern, which would make a
/// pattern mean one thing typed and another untyped; a guard compares with one instead. `bound` holds the names that
/// the enclosing patterns bind, innermost last, so that a binding hides a const of the same name.
fn free_names_are_consts(expr: &mut Expr, bound: &mut Vec<String>) {
    use syntax::*;
    fn walk(expr: &mut Expr, bound: &mut Vec<String>) {
        free_names_are_consts(expr, bound)
    }
    match &mut expr.kind {
        ExprKind::Var(name) => {
            if !bound.contains(name) && !matches!(name.as_str(), "true" | "false" | "null") {
                expr.kind = ExprKind::Const(name.clone());
            }
        }
        ExprKind::Values | ExprKind::Lit(_) | ExprKind::Const(_) => {}
        ExprKind::Ctor { body, .. } => match body {
            None => {}
            Some(CtorBody::Record { fields, base }) => {
                fields.iter_mut().for_each(|f| walk(&mut f.value, bound));
                if let Some(base) = base {
                    walk(base, bound);
                }
            }
            Some(CtorBody::Tuple(args)) => args.iter_mut().for_each(|a| walk(&mut a.value, bound)),
            Some(CtorBody::Array(items)) => items.iter_mut().for_each(|e| walk(e, bound)),
        },
        ExprKind::Record { fields, base } => {
            fields.iter_mut().for_each(|f| walk(&mut f.value, bound));
            if let Some(base) = base {
                walk(base, bound);
            }
        }
        ExprKind::Array(items) => items.iter_mut().for_each(|e| walk(e, bound)),
        ExprKind::Field(of, _) | ExprKind::Position(of, _) | ExprKind::Cast(of, _) | ExprKind::Unary(_, of) => {
            walk(of, bound)
        }
        ExprKind::Index(of, index) => {
            walk(of, bound);
            walk(index, bound);
        }
        ExprKind::Method { receiver, args, .. } => {
            walk(receiver, bound);
            args.iter_mut().for_each(|a| walk(a, bound));
        }
        ExprKind::Closure(closure) => {
            let closure = Rc::make_mut(closure);
            let mark = bound.len();
            closure.params.iter().for_each(|p| pattern_names(p, bound));
            walk(&mut closure.body, bound);
            bound.truncate(mark);
        }
        ExprKind::Binary(_, a, b)
        | ExprKind::Range { start: a, end: b, .. }
        | ExprKind::Assign {
            target: a, value: b, ..
        } => {
            walk(a, bound);
            walk(b, bound);
        }
        ExprKind::If { branches, otherwise } => {
            for (cond, then) in branches {
                walk(cond, bound);
                walk(then, bound);
            }
            walk(otherwise, bound);
        }
        ExprKind::Match { scrutinee, arms } => {
            walk(scrutinee, bound);
            for arm in arms {
                let mark = bound.len();
                pattern_names(&arm.pattern, bound);
                if let Some(guard) = &mut arm.guard {
                    walk(guard, bound);
                }
                walk(&mut arm.body, bound);
                bound.truncate(mark);
            }
        }
        ExprKind::Matches(subject, _) => walk(subject, bound),
    }
}

/// Adds the names that a pattern binds to `names`.
fn pattern_names(p: &syntax::Pattern, names: &mut Vec<String>) {
    use syntax::*;
    match &p.kind {
        PatternKind::Wild | PatternKind::Lit(_) => {}
        PatternKind::Bind(name) => names.push(name.clone()),
        PatternKind::At(name, inner) => {
            names.push(name.clone());
            pattern_names(inner, names);
        }
        PatternKind::Or(all) => all.iter().for_each(|p| pattern_names(p, names)),
        PatternKind::Ctor { body, .. } => match body {
            None => {}
            Some(PatBody::Record { fields, .. }) => fields.iter().for_each(|f| pattern_names(&f.pattern, names)),
            Some(PatBody::Tuple { args, .. }) => args.iter().for_each(|a| pattern_names(&a.pattern, names)),
            Some(PatBody::Array { items, rest_as, .. }) => {
                items.iter().for_each(|p| pattern_names(p, names));
                names.extend(rest_as.iter().cloned());
            }
        },
        PatternKind::Record { fields, .. } => fields.iter().for_each(|f| pattern_names(&f.pattern, names)),
        PatternKind::Array { items, rest_as, .. } => {
            items.iter().for_each(|p| pattern_names(p, names));
            names.extend(rest_as.iter().cloned());
        }
    }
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
    match parse_source(&source.text, experimental).1 {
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

/// Visits the constructor names of a query in the order in which they are written, in expressions and in patterns, so
/// that a typed query can resolve them and then put the resolved names back in the same order.
fn visit_names(expr: &mut Expr, visit: &mut dyn FnMut(&mut String, crate::diagnostics::Pos)) {
    use syntax::*;
    fn pattern(p: &mut Pattern, visit: &mut dyn FnMut(&mut String, crate::diagnostics::Pos)) {
        let pos = p.pos;
        match &mut p.kind {
            PatternKind::Wild | PatternKind::Bind(_) | PatternKind::Lit(_) => {}
            PatternKind::At(_, inner) => pattern(inner, visit),
            PatternKind::Or(all) => all.iter_mut().for_each(|p| pattern(p, visit)),
            PatternKind::Ctor { name, body } => {
                // The consts of the prelude, as `true` is in a pattern, are compared by their names.
                if !crate::convert::is_const_name(name) {
                    visit(name, pos);
                }
                match body {
                    None => {}
                    Some(PatBody::Record { fields, .. }) => {
                        fields.iter_mut().for_each(|f| pattern(&mut f.pattern, visit))
                    }
                    Some(PatBody::Tuple { args, .. }) => args.iter_mut().for_each(|a| pattern(&mut a.pattern, visit)),
                    Some(PatBody::Array { items, .. }) => items.iter_mut().for_each(|p| pattern(p, visit)),
                }
            }
            PatternKind::Record { fields, .. } => fields.iter_mut().for_each(|f| pattern(&mut f.pattern, visit)),
            PatternKind::Array { items, .. } => items.iter_mut().for_each(|p| pattern(p, visit)),
        }
    }
    let pos = expr.pos;
    match &mut expr.kind {
        ExprKind::Values | ExprKind::Var(_) | ExprKind::Lit(_) => {}
        ExprKind::Const(name) => visit(name, pos),
        ExprKind::Ctor { name, body } => {
            visit(name, pos);
            match body {
                None => {}
                Some(CtorBody::Record { fields, base }) => {
                    fields.iter_mut().for_each(|f| visit_names(&mut f.value, visit));
                    if let Some(base) = base {
                        visit_names(base, visit);
                    }
                }
                Some(CtorBody::Tuple(args)) => args.iter_mut().for_each(|a| visit_names(&mut a.value, visit)),
                Some(CtorBody::Array(items)) => items.iter_mut().for_each(|e| visit_names(e, visit)),
            }
        }
        ExprKind::Record { fields, base } => {
            fields.iter_mut().for_each(|f| visit_names(&mut f.value, visit));
            if let Some(base) = base {
                visit_names(base, visit);
            }
        }
        ExprKind::Array(items) => items.iter_mut().for_each(|e| visit_names(e, visit)),
        ExprKind::Field(of, _) | ExprKind::Position(of, _) | ExprKind::Cast(of, _) | ExprKind::Unary(_, of) => {
            visit_names(of, visit)
        }
        ExprKind::Index(of, index) => {
            visit_names(of, visit);
            visit_names(index, visit);
        }
        ExprKind::Method { receiver, args, .. } => {
            visit_names(receiver, visit);
            args.iter_mut().for_each(|a| visit_names(a, visit));
        }
        ExprKind::Closure(closure) => {
            let closure = Rc::make_mut(closure);
            closure.params.iter_mut().for_each(|p| pattern(p, visit));
            visit_names(&mut closure.body, visit);
        }
        ExprKind::Binary(_, a, b) | ExprKind::Range { start: a, end: b, .. } => {
            visit_names(a, visit);
            visit_names(b, visit);
        }
        ExprKind::If { branches, otherwise } => {
            for (cond, then) in branches {
                visit_names(cond, visit);
                visit_names(then, visit);
            }
            visit_names(otherwise, visit);
        }
        ExprKind::Match { scrutinee, arms } => {
            visit_names(scrutinee, visit);
            for arm in arms {
                pattern(&mut arm.pattern, visit);
                if let Some(guard) = &mut arm.guard {
                    visit_names(guard, visit);
                }
                visit_names(&mut arm.body, visit);
            }
        }
        ExprKind::Matches(subject, p) => {
            visit_names(subject, visit);
            pattern(p, visit);
        }
        ExprKind::Assign { target, value, .. } => {
            visit_names(target, visit);
            visit_names(value, visit);
        }
    }
}

/// The constructor names of a query, with their positions, in the order in which they are written.
pub fn constructor_names(expr: &Expr) -> Vec<(String, crate::diagnostics::Pos)> {
    let mut copy = expr.clone();
    let mut names = Vec::new();
    visit_names(&mut copy, &mut |name, pos| names.push((name.clone(), pos)));
    names
}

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
    });
    let target = inputs.target;
    let source_names: Vec<Rc<str>> = inputs.source_names.iter().map(|n| Rc::from(n.as_str())).collect();
    let items: Vec<Item> = inputs
        .values
        .into_iter()
        .map(|(file, value, inferred)| {
            let ty = target.clone().or(inferred).or_else(|| typing.types.type_of(&value));
            Item {
                value,
                src: source_names[file].clone(),
                lit: false,
                ty,
                file,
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

/// A value with each of its names shown by `show`.
fn show_names(value: &Value, show: &dyn Fn(&str) -> String) -> Value {
    use crate::ast::{Argument, Member, TaggedBody, ValueKind};
    let all = |items: &[Value]| items.iter().map(|v| show_names(v, show)).collect::<Vec<_>>();
    let members = |ms: &[Member]| {
        ms.iter()
            .map(|m| Member {
                name: m.name.clone(),
                pos: m.pos,
                value: show_names(&m.value, show),
            })
            .collect::<Vec<_>>()
    };
    let kind = match &value.kind {
        ValueKind::Array(items) => ValueKind::Array(all(items)),
        ValueKind::Record(ms) => ValueKind::Record(members(ms)),
        ValueKind::Tagged { name, body } => ValueKind::Tagged {
            name: show(name),
            body: body.as_ref().map(|b| match b {
                TaggedBody::Record(ms) => TaggedBody::Record(members(ms)),
                TaggedBody::Array(items) => TaggedBody::Array(all(items)),
                TaggedBody::Tuple(args) => TaggedBody::Tuple(
                    args.iter()
                        .map(|a| Argument {
                            name: a.name.clone(),
                            pos: a.pos,
                            value: show_names(&a.value, show),
                        })
                        .collect(),
                ),
            }),
        },
        other => other.clone(),
    };
    Value { pos: value.pos, kind }
}
