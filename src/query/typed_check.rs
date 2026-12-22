//! Checks a typed query against the types before it runs on any value.
//!
//! The untyped check has already checked what the expression itself fixes. This pass adds what the types make
//! knowable: a field or parameter that no constructor of a type has, a pattern whose constructor is not of the type it
//! is matched against, a new value that cannot fit where `update` puts it, and a `match` that does not cover every
//! constructor of its enum, as in Rust. It only knows a type where the types give one: from `--type`, through the
//! fields, parameters and elements of a known type, and from the constructor in a pattern. Where no type is known it
//! says nothing, and the evaluator checks each value as it arrives.

use super::eval::canonical;
use super::parser::QUERY_NAME;
use super::syntax::*;
use super::temporal;
use super::types::{known, Types};
use crate::ast::ValueKind;
use crate::ast::VariantBody;
use crate::diagnostics::{Diagnostic, Pos};
use crate::typecheck::TemporalType;
use crate::typecheck::Ty;
use std::collections::HashMap;

type R<T> = Result<T, Diagnostic>;

fn fail<T>(pos: Pos, message: impl Into<String>) -> R<T> {
    Err(Diagnostic::new(QUERY_NAME, pos, message))
}

/// What the pass knows of an expression: one value, or an iterator, each with the type if it is known.
#[derive(Clone)]
enum TK {
    Val(Option<Ty>),
    Iter(Option<Ty>),
}

fn val(ty: Option<Ty>) -> R<TK> {
    Ok(TK::Val(ty.filter(known)))
}

/// A name as a message shows it, without its project.
fn shown(name: &str) -> &str {
    name.split('@').next().unwrap_or(name)
}

fn ty_text(ty: &Ty) -> String {
    match ty {
        Ty::Nat => "Nat".to_string(),
        Ty::Int => "Int".to_string(),
        Ty::Float => "Float".to_string(),
        Ty::Str => "String".to_string(),
        Ty::Temporal(temporal) => temporal.name().to_string(),
        Ty::Regex => "Regex".to_string(),
        Ty::Array(element) => format!("[{}]", ty_text(element)),
        Ty::Record(_) => "a record".to_string(),
        Ty::Enum(name, _) => shown(name).to_string(),
        _ => "a type that is not known".to_string(),
    }
}

/// Checks a typed query, whose constructor names have been resolved, given the type of every value if it is known.
pub fn check_typed(expr: &Expr, types: &Types, target: Option<&Ty>) -> R<()> {
    let mut checker = Checker {
        types,
        target: target.cloned(),
        scope: Vec::new(),
        checked: HashMap::new(),
    };
    checker.expr(expr).map(|_| ())
}

struct Checker<'t> {
    types: &'t Types,
    target: Option<Ty>,
    scope: Vec<(String, Option<Ty>)>,
    /// What is known of each expression that has been checked, by its address, so that `fits` can find the type of a
    /// part of a child without checking the part again. Checking it again doubles the work at every `walk_match` that
    /// is nested in a child, since the child is checked and then fitted. The query is not changed while it is checked,
    /// and each expression is checked with the same names in scope every time, so what is kept stays true.
    checked: HashMap<*const Expr, TK>,
}

impl Checker<'_> {
    fn lookup(&self, name: &str) -> Option<Ty> {
        self.scope
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .and_then(|(_, ty)| ty.clone())
    }

    /// The type of a field of a value of a type. It is an error if no constructor of the type has the field. The type
    /// is known if every constructor that has the field gives it the same type.
    fn field(&self, ty: &Ty, name: &str, pos: Pos) -> R<Option<Ty>> {
        match ty {
            Ty::Record(fields) => match fields.iter().find(|(n, _)| n == name) {
                Some((_, t)) => Ok(Some(t.clone())),
                None => fail(pos, format!("The record has no field {}", name)),
            },
            Ty::Enum(enum_name, _) => {
                let Some(decl) = self.types.enum_decl(enum_name) else {
                    return Ok(None);
                };
                let mut found: Vec<Ty> = Vec::new();
                for variant in &decl.variants {
                    let t = match &variant.body {
                        VariantBody::Record(_) => self
                            .types
                            .ctor_fields(&variant.name, Some(ty))
                            .and_then(|fs| fs.into_iter().find(|(n, _)| n == name).map(|(_, t)| t)),
                        VariantBody::Tuple(_) => {
                            self.types.tuple_params(&variant.name, Some(ty)).and_then(|(ps, ts)| {
                                ps.iter()
                                    .position(|p| p.name.as_deref() == Some(name))
                                    .map(|i| ts[i].clone())
                            })
                        }
                        _ => None,
                    };
                    found.extend(t);
                }
                if found.is_empty() {
                    return fail(
                        pos,
                        format!("No constructor of {} has a field or a parameter {}", ty_text(ty), name),
                    );
                }
                let first = found[0].clone();
                Ok(found.iter().all(|t| same(t, &first)).then_some(first))
            }
            Ty::Nat | Ty::Int | Ty::Float | Ty::Str | Ty::Temporal(_) | Ty::Regex | Ty::Array(_) => {
                fail(pos, format!("A value of {} has no field {}", ty_text(ty), name))
            }
            _ => Ok(None),
        }
    }

    /// The type of a parameter, by position, of a value of a type, as `field` does for a name.
    fn position(&self, ty: &Ty, n: usize, pos: Pos) -> R<Option<Ty>> {
        let Ty::Enum(enum_name, _) = ty else {
            if known(ty) {
                return fail(pos, format!("A value of {} has no argument {}", ty_text(ty), n));
            }
            return Ok(None);
        };
        let Some(decl) = self.types.enum_decl(enum_name) else {
            return Ok(None);
        };
        let mut found: Vec<Ty> = Vec::new();
        for variant in &decl.variants {
            if let Some((_, ts)) = self.types.tuple_params(&variant.name, Some(ty)) {
                found.extend(ts.get(n).cloned());
            }
        }
        if found.is_empty() {
            return fail(pos, format!("No constructor of {} has an argument {}", ty_text(ty), n));
        }
        let first = found[0].clone();
        Ok(found.iter().all(|t| same(t, &first)).then_some(first))
    }

    fn element(&self, ty: &Ty) -> Option<Ty> {
        match ty {
            Ty::Array(element) => Some((**element).clone()),
            Ty::Enum(enum_name, _) => {
                let decl = self.types.enum_decl(enum_name)?;
                let [variant] = &decl.variants[..] else { return None };
                self.types.ctor_element(&variant.name, Some(ty))
            }
            _ => None,
        }
    }

    fn value(&mut self, expr: &Expr) -> R<Option<Ty>> {
        match self.expr(expr)? {
            TK::Val(ty) => Ok(ty),
            TK::Iter(_) => Ok(None),
        }
    }

    fn expr(&mut self, expr: &Expr) -> R<TK> {
        let found = self.expr_unrecorded(expr)?;
        self.checked.insert(std::ptr::from_ref(expr), found.clone());
        Ok(found)
    }

    fn expr_unrecorded(&mut self, expr: &Expr) -> R<TK> {
        let pos = expr.pos;
        match &expr.kind {
            ExprKind::Values => Ok(TK::Iter(self.target.clone())),
            ExprKind::Var(name) => val(self.lookup(name)),
            ExprKind::Const(name) => val(self.types.constant(name).and_then(|(_, ty)| ty.clone())),
            ExprKind::Lit(lit) => val(Some(match lit {
                Lit::Str(_) => Ty::Str,
                Lit::Fenced(kind) => fenced_type(kind),
                // A number literal adapts to the kind it meets, so it fixes no type here.
                _ => return val(None),
            })),
            ExprKind::Ctor { name, body } => {
                match body {
                    None => {}
                    Some(CtorBody::Record { fields, base }) => {
                        let declared = self.types.ctor_fields(name, None);
                        for f in fields {
                            if let Some(declared) = &declared {
                                if !declared.iter().any(|(n, _)| *n == f.name) {
                                    return fail(f.pos, format!("{} has no field {}", shown(name), f.name));
                                }
                            }
                            self.value(&f.value)?;
                        }
                        if let Some(base) = base {
                            self.value(base)?;
                        }
                    }
                    Some(CtorBody::Tuple(args)) => {
                        let params = self.types.tuple_params(name, None);
                        for a in args {
                            if let (Some(n), Some((ps, _))) = (&a.name, &params) {
                                if !ps.iter().any(|p| p.name.as_deref() == Some(n.as_str())) {
                                    return fail(a.pos, format!("{} has no parameter {}", shown(name), n));
                                }
                            }
                            self.value(&a.value)?;
                        }
                    }
                    Some(CtorBody::Array(items)) => {
                        for item in items {
                            self.value(item)?;
                        }
                    }
                }
                val(self.types.ctor_type(name, None))
            }
            ExprKind::Record { fields, base } => {
                for f in fields {
                    self.value(&f.value)?;
                }
                if let Some(base) = base {
                    self.value(base)?;
                }
                val(None)
            }
            ExprKind::Array(items) => {
                for item in items {
                    self.value(item)?;
                }
                val(None)
            }
            ExprKind::Field(of, name) => match self.value(of)? {
                Some(ty) => val(self.field(&ty, name, pos)?),
                None => val(None),
            },
            ExprKind::Position(of, n) => match self.value(of)? {
                Some(ty) => val(self.position(&ty, *n, pos)?),
                None => val(None),
            },
            ExprKind::Index(of, index) => {
                let ty = self.value(of)?;
                self.value(index)?;
                val(ty.and_then(|t| self.element(&t)))
            }
            ExprKind::Method { receiver, name, args } => self.method(receiver, name, args),
            ExprKind::Closure(_) => val(None),
            ExprKind::Unary(_, operand) | ExprKind::Cast(operand, _) => {
                self.value(operand)?;
                val(None)
            }
            ExprKind::Range { .. } => fail(pos, super::check::RANGE_NOT_A_VALUE),
            ExprKind::Binary(BinOp::In, x, set) => {
                let of = self.value(x)?;
                match &set.kind {
                    ExprKind::Range { start, end, .. } => {
                        for bound in [start, end] {
                            let ty = self.value(bound)?;
                            comparable("in", pos, (x, &of), (bound, &ty))?;
                        }
                    }
                    _ => {
                        // Only an array or a constructor, which can hold the value, is on the right of an `in`.
                        if let Some(ty) = self.value(set)? {
                            if !matches!(ty, Ty::Array(_) | Ty::Record(_) | Ty::Enum(..)) {
                                return fail(
                                    set.pos,
                                    format!(
                                        "in needs an array or a range on its right, and was given a {}",
                                        ty_text(&ty)
                                    ),
                                );
                            }
                        }
                    }
                }
                val(None)
            }
            ExprKind::Binary(BinOp::Regex(_), a, b) => {
                if let Some(ty) = self.value(a)?.filter(|ty| known(ty) && !matches!(ty, Ty::Str)) {
                    return fail(a.pos, super::check::needs_string(&with_article(&ty_text(&ty))));
                }
                if let Some(ty) = self.value(b)?.filter(|ty| known(ty) && !matches!(ty, Ty::Regex)) {
                    return fail(b.pos, super::check::needs_regex(&with_article(&ty_text(&ty))));
                }
                val(None)
            }
            ExprKind::Binary(op, a, b) => {
                let left = self.value(a)?;
                let right = self.value(b)?;
                // A date or time is only ever compared with another of its own type, so a mismatch that the types
                // show is refused before the query runs.
                if matches!(op, BinOp::Eq | BinOp::Ne) || op.is_ordering() {
                    comparable(op.symbol(), pos, (a, &left), (b, &right))?;
                }
                val(None)
            }
            ExprKind::If { branches, otherwise } => {
                let mut found = Vec::new();
                for (cond, then) in branches {
                    self.value(cond)?;
                    found.push(self.value(then)?);
                }
                found.push(self.value(otherwise)?);
                val(common_type(found))
            }
            ExprKind::Match { scrutinee, arms } => {
                let ty = self.value(scrutinee)?;
                let mut found = Vec::new();
                for arm in arms {
                    let mark = self.scope.len();
                    self.pattern(&arm.pattern, ty.as_ref())?;
                    if let Some(guard) = &arm.guard {
                        self.value(guard)?;
                    }
                    found.push(self.value(&arm.body)?);
                    self.scope.truncate(mark);
                }
                if let Some(ty) = &ty {
                    self.exhaustive(ty, arms, pos)?;
                }
                val(common_type(found))
            }
            ExprKind::Matches(subject, pattern) => {
                let ty = self.value(subject)?;
                let mark = self.scope.len();
                self.pattern(pattern, ty.as_ref())?;
                self.scope.truncate(mark);
                val(None)
            }
            ExprKind::Assign { .. } => val(None),
        }
    }

    /// A method of a receiver that the types show to be a date or time.
    fn temporal_method(&mut self, ty: TemporalType, pos: Pos, name: &str, args: &[Expr]) -> R<TK> {
        let mut given = None;
        for arg in args {
            given = self.value(arg)?;
        }
        let Some(method) = temporal::method(name).filter(|_| temporal::has(ty, name)) else {
            return fail(pos, format!("A value of {} has no method {}", ty.name(), name));
        };
        Ok(TK::Val(match method {
            temporal::Method::Part => Some(Ty::Nat),
            temporal::Method::Offset => Some(Ty::Int),
            temporal::Method::Half(half) => Some(Ty::Temporal(half)),
            temporal::Method::Add => {
                if let Some(given) = given.filter(|given| known(given) && !matches!(given, Ty::Nat | Ty::Int)) {
                    return fail(
                        pos,
                        format!("{} takes an Int or a Nat, and this is a {}", name, ty_text(&given)),
                    );
                }
                Some(Ty::Temporal(ty))
            }
            temporal::Method::Since => {
                if let Some(given) = given.filter(|given| known(given) && !same(given, &Ty::Temporal(ty))) {
                    return fail(
                        pos,
                        format!("{} takes a {}, and this is a {}", name, ty.name(), ty_text(&given)),
                    );
                }
                Some(Ty::Int)
            }
        }))
    }

    fn method(&mut self, receiver: &Expr, name: &str, args: &[Expr]) -> R<TK> {
        if let ExprKind::Range { start, end, .. } = &receiver.kind {
            let low = self.value(start)?;
            let high = self.value(end)?;
            for a in args {
                let ty = self.value(a)?;
                if name == "contains" {
                    for (bound, bound_ty) in [(start, &low), (end, &high)] {
                        comparable("contains", a.pos, (a, &ty), (bound, bound_ty))?;
                    }
                }
            }
            if name == "iter" {
                iterable(start, &low)?;
                iterable(end, &high)?;
            }
            return Ok(match name {
                // The elements of a range of whole numbers are of the kind of its bounds, when they say.
                "iter" => TK::Iter(low.or(high).filter(|t| matches!(t, Ty::Nat | Ty::Int))),
                _ => TK::Val(None),
            });
        }
        let r = self.expr(receiver)?;
        if let TK::Val(Some(Ty::Temporal(ty))) = &r {
            return self.temporal_method(*ty, receiver.pos, name, args);
        }
        let closure = args.first().and_then(|a| match &a.kind {
            ExprKind::Closure(c) => Some(c.clone()),
            _ => None,
        });
        // The types of the arguments, so that `unwrap_or` can tell whether its fallback is of the type of what it unwraps.
        let mut given = Vec::new();
        if closure.is_none() {
            for a in args {
                given.push(self.value(a)?);
            }
        }
        match r {
            TK::Iter(element) => {
                let body = match &closure {
                    Some(c) if name == "walk_match" => self.walk_closure(c, element.as_ref())?,
                    Some(c) => self.closure(c, element.as_ref())?,
                    None => None,
                };
                Ok(match name {
                    "map" | "filter_match" => TK::Iter(body),
                    "walk_match" => TK::Iter(element),
                    "flat_map" => TK::Iter(body.and_then(|t| self.element(&t))),
                    "filter" | "take" | "skip" | "filter_map" => {
                        TK::Iter(if name == "filter_map" { None } else { element })
                    }
                    "collect" => TK::Val(element.map(|t| Ty::Array(std::rc::Rc::new(t)))),
                    "count" => TK::Val(Some(Ty::Nat)),
                    "next" | "nth" | "last" | "find" => TK::Val(element.map(option_of)),
                    _ => TK::Val(None),
                })
            }
            TK::Val(ty) => match name {
                "iter" => Ok(TK::Iter(ty.and_then(|t| self.element(&t)))),
                "char_strings" | "split" => Ok(TK::Iter(Some(Ty::Str))),
                "first" | "last" | "get" => Ok(TK::Val(ty.and_then(|t| self.element(&t)).map(option_of))),
                // The inner type of an `Option` stays known, so that what is made of it is still checked. But `unwrap_or`
                // gives its fallback as it is, so the result has that type only if the fallback is known to have it.
                "unwrap_or" => Ok(TK::Val(match (ty, given.first()) {
                    (Some(Ty::Enum(name, args)), Some(Some(fallback)))
                        if is_option(&name) && args.len() == 1 && same(&args[0], fallback) =>
                    {
                        Some(args[0].clone())
                    }
                    _ => None,
                })),
                "len" if matches!(ty, Some(Ty::Str)) => fail(receiver.pos, super::check::STRING_LEN),
                "len" | "char_count" | "byte_len" => Ok(TK::Val(Some(Ty::Nat))),
                "update" => {
                    if let Some(c) = &closure {
                        self.update(c, ty.as_ref())?;
                    }
                    Ok(TK::Val(ty))
                }
                _ => {
                    if let Some(c) = &closure {
                        self.closure(c, None)?;
                    }
                    Ok(TK::Val(None))
                }
            },
        }
    }

    /// Checks a closure whose parameter has a type, if it is known, and gives the type of its body.
    fn closure(&mut self, closure: &Closure, param: Option<&Ty>) -> R<Option<Ty>> {
        let mark = self.scope.len();
        if let Some(p) = closure.params.first() {
            self.pattern(p, param)?;
        }
        let body = self.value(&closure.body);
        self.scope.truncate(mark);
        body
    }

    /// Checks the closure of `walk_match`, whose children must be of the type of the node, so that the walk can go on
    /// to the children's children. An array that is written in the closure has no type of its own, so each item of it
    /// is compared with the node's type, and any other body is compared by the type of its elements.
    fn walk_closure(&mut self, closure: &Closure, node: Option<&Ty>) -> R<Option<Ty>> {
        let mark = self.scope.len();
        if let Some(p) = closure.params.first() {
            self.pattern(p, node)?;
        }
        // The checks happen while the parameter is still in scope, since they look at the names in the children.
        let node = node.filter(|node| known(node)).cloned();
        let failure = self.children(&closure.body, node.as_ref())?;
        self.scope.truncate(mark);
        if let (Some((pos, found)), Some(node)) = (failure, node) {
            return fail(
                pos,
                format!(
                    "The closure of walk_match gives a child that is {}, and the values that it walks are {}",
                    found,
                    ty_text(&node)
                ),
            );
        }
        Ok(None)
    }

    /// Checks the children that a body of `walk_match` gives against the type of the node, and returns the position and
    /// description of the first one that does not fit. An array is checked by its items, and the branches of an `if` or
    /// a `match` each in turn, with the names of a pattern in scope for its arm. Any other body is compared by the
    /// type of its elements, whether it is an array or an iterator. With no node type the body is only checked inside.
    fn children(&mut self, body: &Expr, node: Option<&Ty>) -> R<Option<(Pos, String)>> {
        match (&body.kind, node) {
            (ExprKind::Array(items), Some(node)) => {
                for item in items {
                    // An error in the child, such as a missing field, is reported before the child is compared, since
                    // `fits` takes an expression that cannot be checked as one that fits.
                    self.value(item)?;
                    if !self.fits(item, node) {
                        return Ok(Some((item.pos, self.described(item))));
                    }
                }
                Ok(None)
            }
            (ExprKind::If { branches, otherwise }, _) => {
                for (cond, then) in branches {
                    self.value(cond)?;
                    if let Some(found) = self.children(then, node)? {
                        return Ok(Some(found));
                    }
                }
                self.children(otherwise, node)
            }
            (ExprKind::Match { scrutinee, arms }, _) => {
                let ty = self.value(scrutinee)?;
                let mut found = None;
                for arm in arms {
                    let mark = self.scope.len();
                    self.pattern(&arm.pattern, ty.as_ref())?;
                    if let Some(guard) = &arm.guard {
                        self.value(guard)?;
                    }
                    if found.is_none() {
                        found = self.children(&arm.body, node)?;
                    }
                    self.scope.truncate(mark);
                }
                if let Some(ty) = &ty {
                    self.exhaustive(ty, arms, body.pos)?;
                }
                Ok(found)
            }
            _ => {
                let element = match self.expr(body)? {
                    TK::Iter(element) => element,
                    TK::Val(ty) => ty.and_then(|ty| self.element(&ty)),
                };
                Ok(match (element, node) {
                    (Some(ty), Some(node)) if known(&ty) && !same(&ty, node) => Some((body.pos, ty_text(&ty))),
                    _ => None,
                })
            }
        }
    }

    /// Describes an expression that does not fit, by its kind where it is written out and otherwise by its type.
    fn described(&mut self, expr: &Expr) -> String {
        match &expr.kind {
            ExprKind::Lit(Lit::Nat(_)) => "a Nat".to_string(),
            ExprKind::Lit(Lit::Int(_)) => "an Int".to_string(),
            ExprKind::Lit(Lit::Float(_)) => "a Float".to_string(),
            ExprKind::Lit(Lit::Str(_)) => "a Str".to_string(),
            ExprKind::Record { .. } => "a record".to_string(),
            ExprKind::Array(_) => "an array".to_string(),
            _ => match self.value(expr) {
                Ok(Some(ty)) => ty_text(&ty),
                _ => "a value of another type".to_string(),
            },
        }
    }

    /// Checks the closure of `update`: the path must be in the type, and the new value must fit there.
    fn update(&mut self, closure: &Closure, ty: Option<&Ty>) -> R<()> {
        let ExprKind::Assign { target, op, value } = &closure.body.kind else {
            return Ok(());
        };
        let mark = self.scope.len();
        let checked = match closure.params.first() {
            Some(p) => self.pattern(p, ty),
            None => Ok(()),
        }
        .and_then(|()| self.assignment(closure, target, *op, value));
        // The parameter stays in scope until the new value has been fitted, since fitting it looks at its parts again.
        self.scope.truncate(mark);
        checked
    }

    /// Checks the assignment of an `update`, with the closure's parameter in scope.
    fn assignment(&mut self, closure: &Closure, target: &Expr, op: Option<BinOp>, value: &Expr) -> R<()> {
        let at = self.value(target)?;
        let new = self.value(value)?;
        let Some(at) = at else { return Ok(()) };
        if let Some(op) = op {
            let ok = matches!(at, Ty::Nat | Ty::Int | Ty::Float) || (op == BinOp::Add && matches!(at, Ty::Str));
            if !ok {
                return fail(
                    closure.body.pos,
                    format!("{}= needs a number, and this is {}", op.symbol(), ty_text(&at)),
                );
            }
        }
        if !self.fits(value, &at) {
            let what = match (&value.kind, &new) {
                (ExprKind::Lit(Lit::Nat(_)), _) => "a Nat".to_string(),
                (ExprKind::Lit(Lit::Int(_)), _) => "an Int".to_string(),
                (ExprKind::Lit(Lit::Float(_)), _) => "a Float".to_string(),
                (ExprKind::Record { .. }, _) => "a record".to_string(),
                (ExprKind::Array(_), _) => "an array".to_string(),
                (_, Some(new)) => ty_text(new),
                (_, None) => "a value".to_string(),
            };
            return fail(
                value.pos,
                format!(
                    "The new value is {}, which does not fit where it goes, which is of type {}",
                    what,
                    super::types::type_name(&at)
                ),
            );
        }
        Ok(())
    }

    /// Whether the value of an expression can fit where a type is expected, as far as the expression shows: a literal
    /// by its kind, an array, a record or a constructor by its parts, and anything else by the type it has, if that is
    /// known. Where nothing is known it is taken to fit, and the value is checked when it is made.
    fn fits(&mut self, expr: &Expr, at: &Ty) -> bool {
        if !known(at) {
            return true;
        }
        match (&expr.kind, at) {
            (ExprKind::Lit(Lit::Nat(_)), _) => matches!(at, Ty::Nat | Ty::Int | Ty::Float),
            (ExprKind::Lit(Lit::Int(_)), _) => matches!(at, Ty::Int | Ty::Float),
            (ExprKind::Lit(Lit::Float(_)), _) => matches!(at, Ty::Float),
            (ExprKind::Lit(Lit::Str(_)), _) => matches!(at, Ty::Str),
            (ExprKind::Lit(Lit::Fenced(ValueKind::Regex(_))), _) => matches!(at, Ty::Regex),
            (ExprKind::Lit(Lit::Fenced(kind)), _) => {
                matches!(at, Ty::Temporal(temporal) if TemporalType::of(kind) == Some(*temporal))
            }
            (ExprKind::Array(items), Ty::Array(element)) => items.iter().all(|item| self.fits(item, element)),
            (ExprKind::Array(_), _) => false,
            (ExprKind::Record { fields, base }, Ty::Record(declared)) => {
                let named = fields
                    .iter()
                    .all(|f| declared.iter().any(|(n, t)| *n == f.name && self.fits(&f.value, t)));
                named && (base.is_some() || fields.len() == declared.len())
            }
            (ExprKind::Record { .. }, _) => false,
            (ExprKind::Var(name), Ty::Enum(enum_name, _)) if matches!(name.as_str(), "true" | "false") => {
                canonical(shown(enum_name)) == "Bool"
            }
            (ExprKind::Ctor { name, body }, Ty::Enum(enum_name, _)) => {
                match self.types.ctor(name) {
                    Some((decl, _)) if decl.name != *enum_name => return false,
                    Some(_) => {}
                    None => return true,
                }
                match body {
                    None => true,
                    Some(CtorBody::Record { fields, base }) => match self.types.ctor_fields(name, Some(at)) {
                        Some(declared) => {
                            let named = fields
                                .iter()
                                .all(|f| declared.iter().any(|(n, t)| *n == f.name && self.fits(&f.value, t)));
                            named && (base.is_some() || fields.len() == declared.len())
                        }
                        None => false,
                    },
                    Some(CtorBody::Array(items)) => match self.types.ctor_element(name, Some(at)) {
                        Some(element) => items.iter().all(|item| self.fits(item, &element)),
                        None => false,
                    },
                    Some(CtorBody::Tuple(args)) => match self.types.tuple_params(name, Some(at)) {
                        Some((params, tys)) => {
                            let mut position = 0;
                            args.iter().all(|a| {
                                let index = match &a.name {
                                    Some(n) => params.iter().position(|p| p.name.as_deref() == Some(n.as_str())),
                                    None => {
                                        position += 1;
                                        Some(position - 1).filter(|i| *i < params.len())
                                    }
                                };
                                index.is_some_and(|i| self.fits(&a.value, &tys[i]))
                            })
                        }
                        None => false,
                    },
                }
            }
            (ExprKind::Ctor { .. }, _) => false,
            _ => {
                let found = match self.checked.get(&std::ptr::from_ref(expr)) {
                    Some(TK::Val(ty)) => Ok(ty.clone()),
                    Some(TK::Iter(_)) => Ok(None),
                    None => self.value(expr),
                };
                match found {
                    Ok(Some(new)) => compatible(&new, at),
                    _ => true,
                }
            }
        }
    }

    /// Binds the names of a pattern with their types, and checks that a constructor in it is of the type it is
    /// matched against.
    fn pattern(&mut self, pattern: &Pattern, ty: Option<&Ty>) -> R<()> {
        match &pattern.kind {
            PatternKind::Lit(Lit::Fenced(kind)) => {
                let found = fenced_type(kind);
                match ty {
                    Some(ty) if known(ty) && !same(ty, &found) => fail(
                        pattern.pos,
                        format!("A {} never matches a value of {}", ty_text(&found), ty_text(ty)),
                    ),
                    _ => Ok(()),
                }
            }
            PatternKind::Wild | PatternKind::Lit(_) => Ok(()),
            PatternKind::Bind(name) => {
                self.scope.push((name.clone(), ty.cloned()));
                Ok(())
            }
            PatternKind::At(name, inner) => {
                self.pattern(inner, ty)?;
                self.scope.push((name.clone(), ty.cloned()));
                Ok(())
            }
            PatternKind::Or(alternatives) => {
                // Every alternative binds the same names, which the untyped check made sure of. A name keeps a type
                // only if every alternative gives it the same one; otherwise the value is checked when it arrives.
                let before = self.scope.len();
                let mut merged: Vec<(String, Option<Ty>)> = Vec::new();
                for (i, p) in alternatives.iter().enumerate() {
                    self.pattern(p, ty)?;
                    let bound: Vec<(String, Option<Ty>)> = self.scope.drain(before..).collect();
                    if i == 0 {
                        merged = bound;
                    } else {
                        for (name, t) in &mut merged {
                            let other = bound.iter().find(|(n, _)| n == name).and_then(|(_, t)| t.as_ref());
                            if !matches!((&*t, other), (Some(x), Some(y)) if same(x, y)) {
                                *t = None;
                            }
                        }
                    }
                }
                self.scope.extend(merged);
                Ok(())
            }
            PatternKind::Ctor { name, body } => {
                if crate::convert::is_const_name(name) {
                    return Ok(());
                }
                if let (Some(Ty::Enum(enum_name, _)), Some((decl, _))) = (ty, self.types.ctor(name)) {
                    if decl.name != *enum_name {
                        return fail(
                            pattern.pos,
                            format!(
                                "{} is a constructor of {}, so it never matches a value of {}",
                                shown(name),
                                shown(&decl.name),
                                shown(enum_name)
                            ),
                        );
                    }
                }
                let ty = self.types.ctor_type(name, ty);
                match body {
                    None => Ok(()),
                    Some(PatBody::Record { fields, .. }) => {
                        let declared = self.types.ctor_fields(name, ty.as_ref());
                        for f in fields {
                            let field_ty = match &declared {
                                Some(declared) => match declared.iter().find(|(n, _)| *n == f.name) {
                                    Some((_, t)) => Some(t.clone()),
                                    None => return fail(f.pos, format!("{} has no field {}", shown(name), f.name)),
                                },
                                None => None,
                            };
                            self.pattern(&f.pattern, field_ty.as_ref())?;
                        }
                        Ok(())
                    }
                    Some(PatBody::Tuple { args, .. }) => {
                        let params = self.types.tuple_params(name, ty.as_ref());
                        let mut position = 0;
                        for a in args {
                            let arg_ty = match (&a.name, &params) {
                                (Some(n), Some((ps, ts))) => match ps.iter().position(|p| p.name.as_deref() == Some(n))
                                {
                                    Some(i) => Some(ts[i].clone()),
                                    None => return fail(a.pos, format!("{} has no parameter {}", shown(name), n)),
                                },
                                (None, Some((_, ts))) => {
                                    position += 1;
                                    ts.get(position - 1).cloned()
                                }
                                _ => None,
                            };
                            self.pattern(&a.pattern, arg_ty.as_ref())?;
                        }
                        Ok(())
                    }
                    Some(PatBody::Array { items, rest_as, .. }) => {
                        let element = self.types.ctor_element(name, ty.as_ref());
                        self.items(items, rest_as, element)
                    }
                }
            }
            PatternKind::Record { fields, .. } => {
                for f in fields {
                    let field_ty = match ty {
                        Some(Ty::Record(declared)) => {
                            declared.iter().find(|(n, _)| *n == f.name).map(|(_, t)| t.clone())
                        }
                        _ => None,
                    };
                    self.pattern(&f.pattern, field_ty.as_ref())?;
                }
                Ok(())
            }
            PatternKind::Array { items, rest_as, .. } => {
                let element = ty.and_then(|t| self.element(t));
                self.items(items, rest_as, element)
            }
        }
    }

    /// The elements of an array pattern, each of the type of an element, and the rest, an array of them.
    fn items(&mut self, items: &[Pattern], rest_as: &Option<String>, element: Option<Ty>) -> R<()> {
        items.iter().try_for_each(|p| self.pattern(p, element.as_ref()))?;
        if let Some(name) = rest_as {
            self.scope
                .push((name.clone(), element.map(|e| Ty::Array(std::rc::Rc::new(e)))));
        }
        Ok(())
    }

    /// Checks that the arms of a `match` on a value of an enum cover every constructor of it, as in Rust. An arm covers
    /// a constructor if its pattern is that constructor with a body that always matches, and has no guard. An arm that
    /// always matches covers them all.
    fn exhaustive(&self, ty: &Ty, arms: &[Arm], pos: Pos) -> R<()> {
        let Ty::Enum(enum_name, _) = ty else { return Ok(()) };
        let Some(decl) = self.types.enum_decl(enum_name) else {
            return Ok(());
        };
        let mut covered: Vec<String> = Vec::new();
        for arm in arms.iter().filter(|a| a.guard.is_none()) {
            if covers(&arm.pattern, &mut covered) {
                return Ok(());
            }
        }
        let missing: Vec<&str> = decl
            .variants
            .iter()
            .filter(|v| !covered.iter().any(|c| canonical(c) == canonical(&v.name)))
            .map(|v| shown(&v.name))
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        fail(
            pos,
            format!(
                "The match does not cover {} of {}; add an arm for it, or _ for the rest",
                missing.join(", "),
                shown(enum_name)
            ),
        )
    }
}

/// Whether a pattern always matches, or else adds the constructors that it covers.
fn covers(pattern: &Pattern, covered: &mut Vec<String>) -> bool {
    match &pattern.kind {
        PatternKind::Wild | PatternKind::Bind(_) => true,
        PatternKind::At(_, inner) => covers(inner, covered),
        PatternKind::Or(all) => all.iter().any(|p| covers(p, covered)),
        PatternKind::Ctor { name, body } => {
            let whole = match body {
                None => true,
                Some(PatBody::Record { fields, .. }) => fields.iter().all(|f| f.pattern.is_irrefutable()),
                Some(PatBody::Tuple { args, .. }) => args.iter().all(|a| a.pattern.is_irrefutable()),
                Some(PatBody::Array { items, rest, .. }) => *rest && items.is_empty(),
            };
            if whole {
                covered.push(name.clone());
            }
            false
        }
        _ => false,
    }
}

/// The name of a type with the article that it takes in a message, as `an Int`.
fn with_article(name: &str) -> String {
    let article = if name.starts_with(['A', 'E', 'I', 'O']) {
        "an"
    } else {
        "a"
    };
    format!("{} {}", article, name)
}

/// The type of a literal that is a string after the name of its type.
fn fenced_type(kind: &ValueKind) -> Ty {
    match TemporalType::of(kind) {
        Some(temporal) => Ty::Temporal(temporal),
        // The other such literal is a regex.
        None => Ty::Regex,
    }
}

/// Refuses a comparison, by `symbol`, of a date or time with a value that the types show to be of another type, or
/// with a number. A number whose kind is left open, such as a literal, has no type here, but no number is ever
/// compared with a date or time, whatever its kind.
fn comparable(symbol: &str, pos: Pos, a: (&Expr, &Option<Ty>), b: (&Expr, &Option<Ty>)) -> R<()> {
    let (a, left) = a;
    let (b, right) = b;
    for (ty, other) in [(left, b), (right, a)] {
        if let Some(ty @ (Ty::Temporal(_) | Ty::Regex)) = ty {
            if certainly_number(other) {
                return fail(
                    pos,
                    format!(
                        "{} compares a {} with a number, and they have no common type",
                        symbol,
                        ty_text(ty)
                    ),
                );
            }
        }
    }
    if let (Some(left), Some(right)) = (left, right) {
        // A date, a time and a regex each have nothing in common with any other type.
        let apart = |ty: &Ty| matches!(ty, Ty::Temporal(_) | Ty::Regex);
        if (apart(left) || apart(right)) && known(left) && known(right) && !same(left, right) {
            return fail(
                pos,
                format!(
                    "{} compares a {} with a {}, and they have no common type",
                    symbol,
                    ty_text(left),
                    ty_text(right)
                ),
            );
        }
    }
    Ok(())
}

/// Refuses a range of bounds that the types show cannot be iterated, as the untyped check does for literal bounds.
fn iterable(bound: &Expr, ty: &Option<Ty>) -> R<()> {
    match ty {
        Some(Ty::Float) => fail(
            bound.pos,
            "A Float range cannot be iterated; use in or contains to ask whether a value is inside it",
        ),
        Some(ty) if !matches!(ty, Ty::Nat | Ty::Int) => fail(
            bound.pos,
            format!(
                "Only a range of whole numbers can be iterated, and this is {}",
                ty_text(ty)
            ),
        ),
        _ => Ok(()),
    }
}

/// Whether two types are the same, as far as their outermost form tells.
/// Whether an expression gives a number whatever the data, though it may leave the kind of the number open: a number
/// literal, a negation, a cast, or arithmetic. A `+` gives a number only when one side is certainly a number, since
/// two strings give a string.
fn certainly_number(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Lit(Lit::Nat(_) | Lit::Int(_) | Lit::Float(_)) => true,
        ExprKind::Unary(UnOp::Neg, _) | ExprKind::Cast(..) => true,
        ExprKind::Binary(BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem, ..) => true,
        ExprKind::Binary(BinOp::Add, a, b) => certainly_number(a) || certainly_number(b),
        _ => false,
    }
}

/// The type of an `Option` of `inner`, which is what `first`, `get` and `next` give.
fn option_of(inner: Ty) -> Ty {
    Ty::Enum(OPTION.to_string(), std::rc::Rc::new(vec![inner]))
}

/// The name that the types give the `Option` of the prelude, which a field declared as `Option<T>` has.
const OPTION: &str = "Option@constructo.prelude";

/// Whether a name is that of `Option`, as the types write it or as the values do, which have no project.
fn is_option(name: &str) -> bool {
    name == OPTION || name == "Option"
}

/// The type that every one of the branches of an `if` or a `match` has, if each is known and they agree, and otherwise
/// none, since the branch that is taken is only known when the query runs.
fn common_type(branches: Vec<Option<Ty>>) -> Option<Ty> {
    let mut common: Option<Ty> = None;
    for branch in branches {
        let branch = branch?;
        match &common {
            None => common = Some(branch),
            Some(found) if same(found, &branch) => {}
            Some(_) => return None,
        }
    }
    common
}

fn same(a: &Ty, b: &Ty) -> bool {
    agree(a, b, false)
}

/// Whether two types agree, comparing their arguments, elements and fields. A part that is not known agrees with
/// anything when `lenient`, and with nothing otherwise.
fn agree(a: &Ty, b: &Ty, lenient: bool) -> bool {
    if !known(a) || !known(b) {
        return lenient;
    }
    match (a, b) {
        (Ty::Enum(x, xs), Ty::Enum(y, ys)) => {
            x == y && xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(p, q)| agree(p, q, lenient))
        }
        (Ty::Array(x), Ty::Array(y)) => agree(x, y, lenient),
        (Ty::Record(xs), Ty::Record(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys.iter())
                    .all(|((n, p), (m, q))| n == m && agree(p, q, lenient))
        }
        (Ty::Temporal(x), Ty::Temporal(y)) => x == y,
        (x, y) => std::mem::discriminant(x) == std::mem::discriminant(y),
    }
}

/// The type that values of two types have when they are put in one array: the same type, with each number the wider
/// of the two, as the inference of the types joins `[1, 2.5]` into `[Float]`. A part that is not known in either stays
/// not known, since a type that is narrower than one of the values would misread it. Types that do not join have none.
pub(super) fn join(a: &Ty, b: &Ty) -> Option<Ty> {
    if !known(a) {
        return Some(a.clone());
    }
    if !known(b) {
        return Some(b.clone());
    }
    let rank = |t: &Ty| match t {
        Ty::Nat => Some(0),
        Ty::Int => Some(1),
        Ty::Float => Some(2),
        _ => None,
    };
    match (a, b) {
        (x, y) if rank(x).is_some() && rank(y).is_some() => {
            Some(if rank(x) >= rank(y) { x.clone() } else { y.clone() })
        }
        (Ty::Str, Ty::Str) => Some(Ty::Str),
        (Ty::Temporal(x), Ty::Temporal(y)) if x == y => Some(Ty::Temporal(*x)),
        (Ty::Regex, Ty::Regex) => Some(Ty::Regex),
        (Ty::Array(x), Ty::Array(y)) => Some(Ty::Array(std::rc::Rc::new(join(x, y)?))),
        (Ty::Record(xs), Ty::Record(ys)) if xs.len() == ys.len() => {
            // The fields are paired by name and not by position, as `compatible` pairs them, and the join keeps the
            // order of the first. The lengths are equal and the names of a record differ, so every field of one is a
            // field of the other.
            let mut fields = Vec::new();
            for (n, p) in xs.iter() {
                let (_, q) = ys.iter().find(|(m, _)| m == n)?;
                fields.push((n.clone(), join(p, q)?));
            }
            Some(Ty::Record(std::rc::Rc::new(fields)))
        }
        (Ty::Enum(x, xs), Ty::Enum(y, ys)) if x == y && xs.len() == ys.len() => {
            let args = xs
                .iter()
                .zip(ys.iter())
                .map(|(p, q)| join(p, q))
                .collect::<Option<Vec<_>>>()?;
            Some(Ty::Enum(x.clone(), std::rc::Rc::new(args)))
        }
        _ => None,
    }
}

/// Whether a value of one type can go where another is expected, with the widening of numbers.
pub(super) fn compatible(new: &Ty, at: &Ty) -> bool {
    match (new, at) {
        (Ty::Nat, Ty::Int | Ty::Float) | (Ty::Int, Ty::Float) => true,
        (x, y) if !known(x) || !known(y) => true,
        // A number widens where it is inside another type too, as it does when the value is fitted as the query runs.
        (Ty::Array(x), Ty::Array(y)) => compatible(x, y),
        // The fields are paired by name and not by position, as `fits` and the checker do, so the order that the
        // fields are declared in makes no difference. The lengths are equal and the names of a record differ, so
        // every field of one is a field of the other.
        (Ty::Record(xs), Ty::Record(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .all(|(n, p)| ys.iter().any(|(m, q)| n == m && compatible(p, q)))
        }
        (Ty::Enum(x, xs), Ty::Enum(y, ys)) => {
            x == y && xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(p, q)| compatible(p, q))
        }
        (x, y) => agree(x, y, true),
    }
}
