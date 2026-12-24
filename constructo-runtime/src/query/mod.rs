//! What evaluating an expression of the query language needs: reading it, and running it over values. A `where` of a
//! types file is such an expression. It is for `constructo` and the runtime itself, and not a part of the API that
//! generated code relies on.

pub mod check;
pub mod eval;
pub mod lexer;
pub mod number;
pub mod parser;
pub mod syntax;
pub mod temporal;
pub mod types;

use crate::ast::{Argument, Member, TaggedBody, Value, ValueKind, Variant, VariantBody, WhereClause};
use crate::diagnostics::{Diagnostic, Pos};
use std::rc::Rc;
use syntax::Expr;

/// Whether a name is that of a const, which starts with a lower-case letter, rather than of a constructor.
pub fn is_const_name(name: &str) -> bool {
    let last = name.rsplit("::").next().unwrap_or(name);
    last.chars().next().is_some_and(|c| c.is_lowercase() || c == '_')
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
pub fn where_expr(clause: &WhereClause, fields: Vec<String>) -> Result<Expr, Diagnostic> {
    let chars: Vec<char> = clause.text.chars().collect();
    let (mut expr, _, _) = parser::parse_prefix(&chars, clause.pos)?;
    free_names_are_consts(&mut expr, &mut { fields });
    Ok(expr)
}

/// The names that are a constructor's own in its `where`: `self`, and then the names of its fields or parameters.
pub fn where_names(variant: &Variant) -> Vec<String> {
    let mut names = vec!["self".to_string()];
    match &variant.body {
        VariantBody::Record(fields) => names.extend(fields.iter().map(|f| f.name.clone())),
        VariantBody::Tuple(parameters) => names.extend(parameters.iter().filter_map(|p| p.name.clone())),
        VariantBody::Unit | VariantBody::Array(_) => {}
    }
    names
}

/// The expression of a `where`, with the names of constructors and consts as they have been resolved.
pub fn where_resolved(clause: &WhereClause, variant: &Variant) -> Result<Expr, Diagnostic> {
    let mut expr = where_expr(clause, where_names(variant))?;
    let mut resolved = clause.names.iter();
    visit_names(&mut expr, &mut |name, _| {
        if let Some(next) = resolved.next() {
            name.clone_from(next);
        }
    });
    Ok(expr)
}

/// Makes each name that no pattern binds a `Const`, except the consts of the prelude, which the query treats as values
/// of its own. A pattern always binds a lower-case name, so a const is never compared in a pattern, which would make a
/// pattern mean one thing typed and another untyped; a guard compares with one instead. `bound` holds the names that
/// the enclosing patterns bind, innermost last, so that a binding hides a const of the same name.
pub fn free_names_are_consts(expr: &mut Expr, bound: &mut Vec<String>) {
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

/// Visits the constructor names of a query in the order in which they are written, in expressions and in patterns, so
/// that a typed query can resolve them and then put the resolved names back in the same order.
pub fn visit_names(expr: &mut Expr, visit: &mut dyn FnMut(&mut String, Pos)) {
    use syntax::*;
    fn pattern(p: &mut Pattern, visit: &mut dyn FnMut(&mut String, Pos)) {
        let pos = p.pos;
        match &mut p.kind {
            PatternKind::Wild | PatternKind::Bind(_) | PatternKind::Lit(_) => {}
            PatternKind::At(_, inner) => pattern(inner, visit),
            PatternKind::Or(all) => all.iter_mut().for_each(|p| pattern(p, visit)),
            PatternKind::Ctor { name, body } => {
                // The consts of the prelude, as `true` is in a pattern, are compared by their names.
                if !is_const_name(name) {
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
pub fn constructor_names(expr: &Expr) -> Vec<(String, Pos)> {
    let mut copy = expr.clone();
    let mut names = Vec::new();
    visit_names(&mut copy, &mut |name, pos| names.push((name.clone(), pos)));
    names
}

/// A value with each of its names shown by `show`.
pub fn show_names(value: &Value, show: &dyn Fn(&str) -> String) -> Value {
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
