//! Checks a typed query against the types before it runs on any value.
//!
//! The untyped check has already checked what the expression itself fixes. This pass adds what the types make
//! knowable: a field or parameter that no constructor of a type has, a pattern whose constructor is not of the type it
//! is matched against, a new value that cannot fit where `update` puts it, and a `match` that does not cover every
//! constructor of its enum, as in Rust. It only knows a type where the types give one: from `--type`, through the
//! fields, parameters and elements of a known type, and from the constructor in a pattern. Where no type is known it
//! says nothing, and the evaluator checks each value as it arrives.

use super::check::{article, compatible_numbers, does_not_fit, not_a_base, receiver_has, widens, Fixed, Part};
use super::eval::canonical;
use super::number::kind_of;
use super::parser::QUERY_NAME;
use super::syntax::*;
use super::temporal;
use super::types::{agree, compatible, is_open, known, number_type, open, type_name, unites, written};
use super::types::{shared_pair, written_type, Agreement, Compared, SharedPair, TypeArguments, Types};
use crate::ast::{Argument, EnumDecl, Type, Value, ValueKind, Variant, VariantBody};
use crate::diagnostics::{Diagnostic, Pos};
use crate::typecheck::{bind_arguments, TemporalType, Ty};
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
    Ok(TK::Val(ty.filter(telling)))
}

/// A name as a message shows it, without its project.
fn shown(name: &str) -> &str {
    name.split('@').next().unwrap_or(name)
}

/// The names of the fields that a record gives.
fn names_of(fields: &[FieldInit]) -> Vec<&str> {
    fields.iter().map(|f| f.name.as_str()).collect()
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
        Ty::Enum(name, _) => shown(name).trim_start_matches(OPAQUE).to_string(),
        _ => match written(ty) {
            Some(kind) => ty_text(&number_type(kind)),
            None => "a type that is not known".to_string(),
        },
    }
}

/// A type with its type arguments, elements and fields, where `ty_text` would not tell two types apart.
fn full_text(ty: &Ty) -> String {
    type_name(ty).replace(OPAQUE, "")
}

/// Checks a typed query, whose constructor names have been resolved, given the type of every value if it is known.
pub fn check_typed(expr: &Expr, types: &Types, target: Option<&Ty>) -> R<()> {
    let mut checker = Checker {
        types,
        target: target.cloned(),
        scope: Vec::new(),
        checked: HashMap::new(),
        own: None,
    };
    checker.expr(expr).map(|_| ())
}

/// Checks the expression of the `where` of a constructor, whose names have been resolved: the types of its fields are
/// those that the constructor declares, with nothing known of a type parameter, and what it gives is a `Bool`.
pub fn check_where(expr: &Expr, types: &Types, decl: &EnumDecl, variant: &Variant) -> R<()> {
    let args = decl.params.iter().map(|p| opaque_type(&p.name)).collect();
    let own = Ty::Enum(decl.name.clone(), std::rc::Rc::new(args));
    let mut checker = Checker {
        types,
        target: None,
        scope: vec![("self".to_string(), Some(own))],
        checked: HashMap::new(),
        own: Some(variant.name.clone()),
    };
    // A field that is called `self` hides the value, as a later name hides an earlier one.
    for (name, ty) in checker.own_arguments() {
        checker.scope.extend(name.map(|name| (name, Some(ty))));
    }
    let found = checker.expr(expr)?;
    let needs = "A where must be a Bool, and";
    match found {
        TK::Iter(_) => fail(expr.pos, format!("{} this is an iterator", needs)),
        TK::Val(ty) => match fixed(expr, &ty) {
            Some(Fixed::Bool) => Ok(()),
            Some(_) => fail(expr.pos, format!("{} this is {}", needs, a_value(expr, &ty))),
            None => fail(expr.pos, format!("{} the types do not show that this is one", needs)),
        },
    }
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
    /// The constructor whose `where` is being checked, of which `self` is a value.
    own: Option<String>,
}

impl<'t> Checker<'t> {
    /// The type of a field of a value of a type. It is an error if no constructor of the type has the field. The type
    /// is known if every constructor that has the field gives it the same type.
    fn field(&self, ty: &Ty, name: &str, pos: Pos) -> R<Option<Ty>> {
        if is_opaque(ty) {
            return fail(
                pos,
                format!("A value of the type parameter {} has no field {}", ty_text(ty), name),
            );
        }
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
        if is_opaque(ty) {
            return fail(
                pos,
                format!("A value of the type parameter {} has no argument {}", ty_text(ty), n),
            );
        }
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

    /// The variant of the constructor whose `where` is being checked, if the expression is its `self`. That `self` is
    /// of this constructor and no other of its enum, which its type alone does not say.
    fn own_variant(&self, of: &Expr) -> Option<&Variant> {
        let is_self = matches!(&of.kind, ExprKind::Var(name) if name == "self")
            && self.scope.iter().rposition(|(name, _)| name == "self") == Some(0);
        let name = self.own.as_deref().filter(|_| is_self)?;
        self.types.ctor(name).map(|(_, variant)| variant)
    }

    /// The arguments of the constructor whose `where` is being checked, in order, with the name of each that has one.
    fn own_arguments(&self) -> Vec<(Option<String>, Ty)> {
        let (Some(name), Some((_, ty))) = (&self.own, self.scope.first()) else {
            return Vec::new();
        };
        if let Some(fields) = self.types.ctor_fields(name, ty.as_ref()) {
            return fields.into_iter().map(|(name, ty)| (Some(name), ty)).collect();
        }
        match self.types.tuple_params(name, ty.as_ref()) {
            Some((params, types)) => params.into_iter().map(|p| p.name).zip(types).collect(),
            None => Vec::new(),
        }
    }

    /// The type of `self.name`, in a `where`.
    #[inline(never)]
    fn own_field(&self, variant: &Variant, field: &str, pos: Pos) -> R<Option<Ty>> {
        match self
            .own_arguments()
            .into_iter()
            .find(|(n, _)| n.as_deref() == Some(field))
        {
            Some((_, ty)) => Ok(Some(ty)),
            None => fail(
                pos,
                format!("{} has no field or parameter {}", shown(&variant.name), field),
            ),
        }
    }

    /// The type of `self.0` and the like, in a `where`.
    #[inline(never)]
    fn own_position(&self, variant: &Variant, n: usize, pos: Pos) -> R<Option<Ty>> {
        let tuple = matches!(variant.body, VariantBody::Tuple(_));
        match self.own_arguments().into_iter().nth(n).filter(|_| tuple) {
            Some((_, ty)) => Ok(Some(ty)),
            None => fail(pos, format!("{} has no argument {}", shown(&variant.name), n)),
        }
    }

    /// Whether the value that an expression gives, which has the type `ty`, may have elements. It may if it is an array
    /// or some constructor of its type has an array for its body, and if the types do not say.
    fn has_elements(&self, of: &Expr, ty: &Ty) -> bool {
        match self.own_variant(of) {
            Some(variant) => matches!(variant.body, VariantBody::Array(_)),
            None => self.type_has_elements(ty),
        }
    }

    /// Whether a value of a type may have elements, as `has_elements` says.
    fn type_has_elements(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Array(_) => true,
            // An enum that is not declared, as `Option` is not in a run without the prelude, is left to the data.
            Ty::Enum(name, _) => {
                !is_opaque(ty)
                    && self
                        .types
                        .enum_decl(name)
                        .is_none_or(|decl| decl.variants.iter().any(|v| matches!(v.body, VariantBody::Array(_))))
            }
            _ => !telling(ty),
        }
    }

    /// The type of the elements of the value that an expression gives, which has the type `ty`.
    fn element_of(&self, of: &Expr, ty: &Ty) -> Option<Ty> {
        match self.own_variant(of) {
            Some(variant) if matches!(variant.body, VariantBody::Array(_)) => {
                self.types.ctor_element(&variant.name, Some(ty))
            }
            _ => self.element(ty),
        }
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

    /// The type of an expression that is a part of another value, such as a field. A number that is written has a type
    /// there, since the whole is all that the check sees of it afterwards.
    fn part(&mut self, expr: &Expr) -> R<Option<Ty>> {
        let ty = self.value(expr)?;
        Ok(ty.or_else(|| literal_number(expr).map(written_type)))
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
            ExprKind::Var(name) => val(match self.scope.iter().rev().find(|(n, _)| n == name) {
                Some((_, ty)) => ty.clone(),
                None => match name.as_str() {
                    "true" | "false" => Some(bool_type()),
                    "null" => Some(option_of(open())),
                    _ => None,
                },
            }),
            ExprKind::Const(name) => val(self.types.constant(name).and_then(|(_, ty)| ty.clone())),
            ExprKind::Lit(lit) => val(Some(match lit {
                Lit::Str(_) => Ty::Str,
                Lit::Fenced(kind) => fenced_type(kind),
                // A number literal adapts to the kind it meets, so it fixes no type here.
                _ => return val(None),
            })),
            ExprKind::Ctor { name, body } => {
                let arguments = self.built(name, body.as_ref(), pos)?;
                val(arguments.map(|arguments| enclosing(arguments.finish())))
            }
            ExprKind::Record { fields, base } => {
                let mut types = Vec::new();
                for f in fields {
                    types.extend(self.part(&f.value)?.map(|ty| (f.name.clone(), ty)));
                }
                if let Some(base) = base {
                    let ty = self.value(base)?;
                    wanted("..", "a record", base, &ty, |f| f == Fixed::Record)?;
                    return val(None);
                }
                val((types.len() == fields.len()).then(|| enclosing(Ty::Record(std::rc::Rc::new(types)))))
            }
            ExprKind::Array(items) => {
                let mut found = Vec::new();
                for item in items {
                    found.push((item, self.value(item)?));
                }
                agreeing("The elements of an array are", &found, together)?;
                // Nothing fixes the type of the elements of an empty array.
                let element = if items.is_empty() {
                    Some(open())
                } else {
                    element_type(&found)
                };
                val(element.map(|t| enclosing(Ty::Array(std::rc::Rc::new(t)))))
            }
            ExprKind::Field(of, name) => match self.value(of)? {
                Some(ty) => val(match self.own_variant(of) {
                    Some(variant) => self.own_field(variant, name, pos)?,
                    None => self.field(&ty, name, pos)?,
                }),
                None => val(None),
            },
            ExprKind::Position(of, n) => match self.value(of)? {
                Some(ty) => val(match self.own_variant(of) {
                    Some(variant) => self.own_position(variant, *n, pos)?,
                    None => self.position(&ty, *n, pos)?,
                }),
                None => val(None),
            },
            ExprKind::Index(of, index) => {
                let ty = self.value(of)?;
                let at = self.value(index)?;
                a_nat("An index", index, &at)?;
                if ty.as_ref().is_some_and(|ty| !self.has_elements(of, ty)) {
                    return fail(
                        of.pos,
                        format!("An index needs an array before it, and this is {}", a_value(of, &ty)),
                    );
                }
                val(ty.and_then(|t| self.element_of(of, &t)))
            }
            ExprKind::Method { receiver, name, args } => self.method(receiver, name, args),
            ExprKind::Closure(_) => val(None),
            ExprKind::Unary(UnOp::Not, operand) => {
                let ty = self.value(operand)?;
                a_bool("!", operand, &ty)?;
                val(Some(bool_type()))
            }
            ExprKind::Unary(UnOp::Neg, operand) => {
                let ty = self.value(operand)?;
                wanted("-", "a number", operand, &ty, |f| matches!(f, Fixed::Num(..)))?;
                val(ty.map(|t| match (written(&t), t) {
                    (Some(NumKind::Nat), _) => written_type(NumKind::Int),
                    (None, Ty::Nat) => Ty::Int,
                    (_, t) => t,
                }))
            }
            ExprKind::Cast(operand, to) => {
                let ty = self.value(operand)?;
                wanted("as", "a number", operand, &ty, |f| matches!(f, Fixed::Num(..)))?;
                val(Some(number_type(*to)))
            }
            ExprKind::Range { .. } => fail(pos, super::check::RANGE_NOT_A_VALUE),
            ExprKind::Binary(op, a, b) => self.binary(*op, a, b, pos),
            ExprKind::If { branches, otherwise } => {
                let mut found = Vec::new();
                for (cond, then) in branches {
                    let ty = self.value(cond)?;
                    a_bool("A condition", cond, &ty)?;
                    found.push((then, self.value(then)?));
                }
                found.push((&**otherwise, self.value(otherwise)?));
                agreeing("The branches give", &found, equated)?;
                val(branch_type(&found))
            }
            ExprKind::Match { scrutinee, arms } => {
                let ty = self.part(scrutinee)?;
                let mut found = Vec::new();
                for arm in arms {
                    let mark = self.scope.len();
                    self.pattern(&arm.pattern, ty.as_ref())?;
                    if let Some(guard) = &arm.guard {
                        let guarded = self.value(guard)?;
                        a_bool("A guard", guard, &guarded)?;
                    }
                    found.push((&arm.body, self.value(&arm.body)?));
                    self.scope.truncate(mark);
                }
                if let Some(ty) = &ty {
                    self.exhaustive(ty, arms, pos)?;
                }
                agreeing("The arms give", &found, equated)?;
                val(branch_type(&found))
            }
            ExprKind::Matches(subject, pattern) => {
                let ty = self.part(subject)?;
                let mark = self.scope.len();
                self.pattern(pattern, ty.as_ref())?;
                self.scope.truncate(mark);
                val(Some(bool_type()))
            }
            ExprKind::Assign { .. } => val(None),
        }
    }

    /// Checks a constructor that the query builds a value with: it has the form that it is declared with, every part
    /// that the declaration requires and no other, and each part fits its type, as far as the types tell. The messages
    /// about the form and the count are those of `check`. What it gives is the type arguments of the value, on which
    /// the parts must agree, or `None` if the constructor is not declared.
    #[inline(never)]
    fn built(&mut self, name: &str, body: Option<&CtorBody>, pos: Pos) -> R<Option<TypeArguments<'t>>> {
        let types = self.types;
        let declared = types.ctor(name).map(|(_, variant)| &variant.body);
        let mut arguments = types.ctor(name).map(|(decl, _)| TypeArguments::new(decl));
        let takes = |form: &str| fail(pos, format!("Constructor {} takes {}", shown(name), form));
        match (declared, body) {
            (Some(VariantBody::Unit), Some(_)) => return takes("no fields"),
            (Some(VariantBody::Record(_)), body) if !matches!(body, Some(CtorBody::Record { .. })) => {
                return takes("a record")
            }
            (Some(VariantBody::Tuple(_)), body) if !matches!(body, Some(CtorBody::Tuple(_))) => {
                return takes("a tuple")
            }
            (Some(VariantBody::Array(_)), body) if !matches!(body, Some(CtorBody::Array(_))) => {
                return takes("an array")
            }
            _ => {}
        }
        match body {
            None => {}
            Some(CtorBody::Record { fields, base }) => {
                let of = match declared {
                    Some(VariantBody::Record(of)) => of.as_slice(),
                    _ => &[],
                };
                let declared = types.ctor_fields(name, None);
                for f in fields {
                    let ty = match &declared {
                        Some(declared) => match declared.iter().zip(of).find(|((n, _), _)| *n == f.name) {
                            Some(((_, ty), of)) => Some((ty, &of.ty)),
                            None => return fail(f.pos, format!("{} has no field {}", shown(name), f.name)),
                        },
                        None => None,
                    };
                    self.part_fits(name, Part::Field(&f.name), &f.value, ty, &mut arguments)?;
                }
                if let Some(base) = base {
                    // The fields that are not given are those of the base, which must be of the same enum. Its type
                    // does not tell which constructor of the enum it is, so that is left to the evaluator. Its type
                    // arguments count only for the fields that it supplies, since those that are given may change them.
                    let found = self.value(base)?;
                    let of_enum = match (&found, types.ctor(name)) {
                        (Some(Ty::Enum(of, _)), Some((decl, _))) => *of == decl.name,
                        (Some(ty), Some(_)) => !known(ty),
                        _ => true,
                    };
                    if !of_enum {
                        return fail(base.pos, not_a_base(shown(name), &a_value(base, &found)));
                    }
                    let supplied = types.ctor_fields(name, found.as_ref()).unwrap_or_default();
                    for ((field, ty), of) in supplied.into_iter().zip(of) {
                        if fields.iter().any(|f| f.name == field) {
                            continue;
                        }
                        if let Err(wanted) = arguments.as_mut().map_or(Ok(()), |a| a.add(&of.ty, Some(&ty))) {
                            let given = in_full(base, &Some(ty));
                            return fail(
                                base.pos,
                                does_not_fit(shown(name), Part::Field(&field), &given, &wanted),
                            );
                        }
                    }
                    return Ok(arguments);
                }
                let optional = types.optional_fields(name, None);
                let missing = declared.iter().flatten().find(|(n, _)| {
                    fields.iter().all(|f| f.name != *n) && optional.iter().all(|(left_out, _)| left_out != n)
                });
                if let Some((field, _)) = missing {
                    return fail(pos, format!("Missing field {} in {}", field, shown(name)));
                }
            }
            Some(CtorBody::Tuple(args)) => {
                let Some((params, tys)) = types.tuple_params(name, None) else {
                    args.iter().try_for_each(|a| self.value(&a.value).map(|_| ()))?;
                    return Ok(arguments);
                };
                let of = match declared {
                    Some(VariantBody::Tuple(of)) => of.as_slice(),
                    _ => &[],
                };
                for a in args {
                    if let Some(n) = a.name.as_deref() {
                        if !params.iter().any(|p| p.name.as_deref() == Some(n)) {
                            return fail(a.pos, format!("{} has no parameter {}", shown(name), n));
                        }
                    }
                }
                // Only the names and the positions of the arguments matter to the binding, so the values are left out.
                let shapes: Vec<Argument> = args
                    .iter()
                    .map(|a| Argument {
                        name: a.name.clone(),
                        pos: a.pos,
                        value: Value {
                            pos: a.pos,
                            kind: ValueKind::Record(Vec::new()),
                        },
                    })
                    .collect();
                let (targets, _) =
                    bind_arguments(pos, shown(name), &params, &shapes).or_else(|e| fail(e.pos, e.message))?;
                for (a, index) in args.iter().zip(targets) {
                    let part = Part::Argument(params[index].name.as_deref(), index);
                    self.part_fits(name, part, &a.value, Some((&tys[index], &of[index].ty)), &mut arguments)?;
                }
            }
            Some(CtorBody::Array(items)) => {
                let element = types.ctor_element(name, None);
                let of = match declared {
                    Some(VariantBody::Array(of)) => Some(of),
                    _ => None,
                };
                for item in items {
                    self.part_fits(name, Part::Element, item, element.as_ref().zip(of), &mut arguments)?;
                }
            }
        }
        Ok(arguments)
    }

    /// Checks a part of a constructor, and that it fits the type that the part is declared with, if that is known. The
    /// type is given both with its type parameters not known and as it is declared, and what the part says of them must
    /// agree with what the parts before it said.
    fn part_fits(
        &mut self,
        ctor: &str,
        part: Part,
        given: &Expr,
        declared: Option<(&Ty, &Type)>,
        arguments: &mut Option<TypeArguments>,
    ) -> R<()> {
        let found = self.part(given)?;
        let Some((at, of)) = declared else { return Ok(()) };
        if !self.fits(given, at) {
            return fail(given.pos, does_not_fit(shown(ctor), part, &a_value(given, &found), at));
        }
        match arguments.as_mut().map_or(Ok(()), |a| a.add(of, found.as_ref())) {
            Ok(()) => Ok(()),
            Err(wanted) => fail(
                given.pos,
                does_not_fit(shown(ctor), part, &in_full(given, &found), &wanted),
            ),
        }
    }

    fn binary(&mut self, op: BinOp, a: &Expr, b: &Expr, pos: Pos) -> R<TK> {
        if op == BinOp::In {
            return self.membership("in", a, b, pos);
        }
        let left = self.value(a)?;
        let right = self.value(b)?;
        match op {
            BinOp::Regex(_) => {
                if let Some(ty) = left.as_ref().filter(|ty| !matches!(ty, Ty::Str)) {
                    return fail(a.pos, super::check::needs_string(&with_article(&ty_text(ty))));
                }
                if let Some(ty) = right.as_ref().filter(|ty| !matches!(ty, Ty::Regex)) {
                    return fail(b.pos, super::check::needs_regex(&with_article(&ty_text(ty))));
                }
                val(Some(bool_type()))
            }
            BinOp::And | BinOp::Or => {
                a_bool(op.symbol(), a, &left)?;
                a_bool(op.symbol(), b, &right)?;
                val(Some(bool_type()))
            }
            _ if op.is_arithmetic() => {
                let allowed = |f: Fixed| matches!(f, Fixed::Num(..)) || (op == BinOp::Add && f == Fixed::Str);
                wanted(op.symbol(), "numbers", a, &left, allowed)?;
                wanted(op.symbol(), "numbers", b, &right, allowed)?;
                let said = format!("{} is given", op.symbol());
                together(&said, pos, (a, &left), (b, &right))?;
                // The result is of the kind of a value, to which a literal adapts. Of two literals it is a literal
                // still, which `literal_number` knows, and a string that is added to is a string.
                let value = arithmetic_type((a, &left), (b, &right));
                val(value.or_else(|| (fixed(a, &left) == Some(Fixed::Str)).then_some(Ty::Str)))
            }
            _ => {
                // A date or time is only ever compared with another of its own type, so a mismatch that the types
                // show is refused before the query runs.
                comparable(op.symbol(), pos, (a, &left), (b, &right))?;
                if op.is_ordering() {
                    ordered(op.symbol(), a, &left)?;
                    ordered(op.symbol(), b, &right)?;
                }
                equated(&format!("{} is given", op.symbol()), pos, (a, &left), (b, &right))?;
                val(Some(bool_type()))
            }
        }
    }

    /// `x in set`, which is also `set.contains(x)`.
    fn membership(&mut self, symbol: &str, x: &Expr, set: &Expr, pos: Pos) -> R<TK> {
        let of = self.value(x)?;
        match &set.kind {
            ExprKind::Range { start, end, .. } => {
                ordered(symbol, x, &of)?;
                for bound in [start, end] {
                    let ty = self.value(bound)?;
                    comparable(symbol, pos, (x, &of), (bound, &ty))?;
                    ordered(symbol, bound, &ty)?;
                    together(&format!("{} is given", symbol), bound.pos, (x, &of), (bound, &ty))?;
                }
            }
            // The items are checked here and only here, since checking the array and then its items would double the
            // work at every `in` that is nested in an item.
            ExprKind::Array(items) => {
                let mut found = Vec::new();
                for item in items {
                    let ty = self.value(item)?;
                    together(&format!("{} is given", symbol), item.pos, (x, &of), (item, &ty))?;
                    found.push((item, ty));
                }
                agreeing("The elements of an array are", &found, together)?;
                // The elements have one type, which their numbers have been widened to, and no element is compared as
                // it is written: `[1, 2]` is a `[Nat]`, whatever is looked for in it.
                if let (Some(element), Some(first)) = (element_type(&found), items.first()) {
                    let element = Some(plain(&element));
                    equated(&format!("{} is given", symbol), first.pos, (x, &of), (set, &element))?;
                }
            }
            _ => {
                // Only an array, or a constructor with an array for its body, is on the right of an `in`.
                let ty = self.value(set)?;
                if ty.as_ref().is_some_and(|ty| !self.has_elements(set, ty)) {
                    return fail(
                        set.pos,
                        format!(
                            "{} needs an array or a range on its right, and was given {}",
                            symbol,
                            a_value(set, &ty)
                        ),
                    );
                }
                if let Some(element) = ty.and_then(|t| self.element_of(set, &t)) {
                    equated(
                        &format!("{} is given", symbol),
                        pos,
                        (x, &of),
                        (set, &Some(element).filter(telling)),
                    )?;
                }
            }
        }
        val(Some(bool_type()))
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
            if name == "contains" {
                return match args {
                    [x] => self.membership("contains", x, receiver, x.pos),
                    _ => val(None),
                };
            }
            let low = self.value(start)?;
            let high = self.value(end)?;
            if name == "iter" {
                iterable(start, &low)?;
                iterable(end, &high)?;
            }
            return Ok(match name {
                // The elements of a range of whole numbers are of the kind of its bounds, when they say.
                "iter" => TK::Iter(low.or(high).filter(|t| matches!(plain(t), Ty::Nat | Ty::Int))),
                _ => TK::Val(None),
            });
        }
        let r = self.expr(receiver)?;
        if let TK::Val(Some(Ty::Temporal(ty))) = &r {
            return self.temporal_method(*ty, receiver.pos, name, args);
        }
        if let TK::Val(ty) = &r {
            self.receiver(receiver, ty, name)?;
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
        if let (Some(arg), Some(ty)) = (args.first(), given.first()) {
            match name {
                "take" | "skip" | "nth" | "get" => a_nat(name, arg, ty)?,
                "split" | "starts_with" | "ends_with" => wanted(name, "a String", arg, ty, |f| f == Fixed::Str)?,
                "contains" => match &r {
                    TK::Val(Some(Ty::Str)) => wanted(name, "a String", arg, ty, |f| f == Fixed::Str)?,
                    TK::Val(Some(of)) => {
                        let element = self.element_of(receiver, of).filter(telling);
                        if element.is_some() {
                            equated("contains is given", arg.pos, (arg, ty), (receiver, &element))?;
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        match r {
            TK::Iter(element) => {
                let body = match &closure {
                    Some(c) if name == "walk_match" => self.walk_closure(c, element.as_ref())?,
                    Some(c) => self.closure(c, element.as_ref())?,
                    None => None,
                };
                if let Some(c) = &closure {
                    match name {
                        "filter" | "any" | "all" | "find" => a_bool(name, &c.body, &body)?,
                        "filter_map" => wanted(name, "an Option", &c.body, &body, |f| f == Fixed::Ctor)?,
                        "flat_map" if body.as_ref().is_some_and(|ty| !self.has_elements(&c.body, ty)) => {
                            return fail(
                                c.body.pos,
                                format!("flat_map needs an array, and this is {}", a_value(&c.body, &body)),
                            );
                        }
                        _ => {}
                    }
                }
                Ok(match name {
                    "map" | "filter_match" => TK::Iter(body),
                    "walk_match" => TK::Iter(element),
                    "flat_map" => TK::Iter(body.and_then(|t| self.element(&t))),
                    "filter" | "take" | "skip" | "filter_map" => {
                        TK::Iter(if name == "filter_map" { None } else { element })
                    }
                    "collect" => TK::Val(element.map(|t| Ty::Array(std::rc::Rc::new(t)))),
                    "count" => TK::Val(Some(Ty::Nat)),
                    "any" | "all" => TK::Val(Some(bool_type())),
                    "next" | "nth" | "last" | "find" => TK::Val(element.map(option_of)),
                    _ => TK::Val(None),
                })
            }
            TK::Val(ty) => match name {
                "iter" => Ok(TK::Iter(ty.and_then(|t| self.element_of(receiver, &t)))),
                "char_strings" | "split" => Ok(TK::Iter(Some(Ty::Str))),
                "first" | "last" | "get" => Ok(TK::Val(ty.and_then(|t| self.element_of(receiver, &t)).map(option_of))),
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
                "is_empty" | "is_some" | "is_none" | "contains" | "starts_with" | "ends_with" => {
                    Ok(TK::Val(Some(bool_type())))
                }
                "trim" | "to_lowercase" | "to_uppercase" => Ok(TK::Val(Some(Ty::Str))),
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

    /// Refuses a method that no value of the type of the receiver has.
    fn receiver(&self, receiver: &Expr, ty: &Option<Ty>, name: &str) -> R<()> {
        let Some(found) = fixed(receiver, ty) else {
            return Ok(());
        };
        let mut has = receiver_has(name, found);
        // The types tell one constructor from another: only some have the methods of an array, and only `Option` has
        // its own. An enum that is not declared, as `Option` is not in a run without the prelude, is left to the data.
        if let Some(Ty::Enum(enum_name, args)) = ty {
            if self.types.enum_decl(enum_name).is_some() && found == Fixed::Ctor {
                has = match name {
                    "len" | "first" | "last" | "get" | "iter" | "is_empty" | "contains" => {
                        self.has_elements(receiver, &Ty::Enum(enum_name.clone(), args.clone()))
                    }
                    "is_some" | "is_none" | "unwrap_or" => is_option(enum_name),
                    _ => has,
                };
            }
        }
        // `len` of a string is refused later, with the names of the two counts.
        if has || (name == "len" && found == Fixed::Str) {
            return Ok(());
        }
        fail(
            receiver.pos,
            format!("{} has no method {}", capitalised(&a_value(receiver, ty)), name),
        )
    }

    /// Checks a closure whose parameter has a type, if it is known, and gives the type of its body.
    fn closure(&mut self, closure: &Closure, param: Option<&Ty>) -> R<Option<Ty>> {
        let mark = self.scope.len();
        if let Some(p) = closure.params.first() {
            self.pattern(p, param)?;
        }
        let body = self.part(&closure.body);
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
            let number = written(&at).is_some() || matches!(at, Ty::Nat | Ty::Int | Ty::Float);
            let ok = number || (op == BinOp::Add && matches!(at, Ty::Str));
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
                (_, Some(_)) => in_full(value, &new),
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
                named
                    && match base {
                        Some(base) => self.inherited_fit(base, None, &names_of(fields), declared),
                        None => fields.len() == declared.len(),
                    }
            }
            (ExprKind::Record { .. }, _) => false,
            (ExprKind::Var(name), Ty::Enum(enum_name, _)) if matches!(name.as_str(), "true" | "false") => {
                enum_name == BOOL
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
                            named
                                && match base {
                                    Some(base) => self.inherited_fit(base, Some(name), &names_of(fields), &declared),
                                    // The check of the constructor has refused one that lacks a field that it needs.
                                    None => true,
                                }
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
                match self.found(expr) {
                    Ok(Some(new)) => compatible(&new, at) && literals_fit(&new, at),
                    // Arithmetic on literals has no type of its own, but has a kind all the same.
                    Ok(None) => literal_number(expr).is_none_or(|kind| literals_fit(&written_type(kind), at)),
                    Err(_) => true,
                }
            }
        }
    }

    /// The type that an expression was found to have, which is worked out if it has not been checked yet.
    fn found(&mut self, expr: &Expr) -> R<Option<Ty>> {
        match self.checked.get(&std::ptr::from_ref(expr)) {
            Some(TK::Val(ty)) => Ok(ty.clone()),
            Some(TK::Iter(_)) => Ok(None),
            None => self.value(expr),
        }
    }

    /// Whether the fields that a record takes from its `..base` fit their declared types, as far as the types tell. The
    /// fields that are `replaced` do not count, since what the base has there is not used. The constructor is that of
    /// the record, if it has one.
    fn inherited_fit(&mut self, base: &Expr, ctor: Option<&str>, replaced: &[&str], declared: &[(String, Ty)]) -> bool {
        // A base that is written out is looked into, since the type of a constructor does not tell its type arguments.
        let written = match (&base.kind, ctor) {
            (ExprKind::Record { fields, base }, None) => Some((fields, base)),
            (
                ExprKind::Ctor {
                    name,
                    body: Some(CtorBody::Record { fields, base }),
                },
                Some(ctor),
            ) if name == ctor => Some((fields, base)),
            _ => None,
        };
        if let Some((fields, further)) = written {
            let fit = fields
                .iter()
                .filter(|f| !replaced.contains(&f.name.as_str()))
                .all(|f| declared.iter().any(|(n, t)| *n == f.name && self.fits(&f.value, t)));
            return fit
                && further.as_ref().is_none_or(|further| {
                    let replaced = [replaced, &names_of(fields)].concat();
                    self.inherited_fit(further, ctor, &replaced, declared)
                });
        }
        let Ok(Some(ty)) = self.found(base) else { return true };
        let inherited = match (&ty, ctor) {
            (Ty::Record(fields), None) => fields.to_vec(),
            (Ty::Enum(..), Some(ctor)) => self.types.ctor_fields(ctor, Some(&ty)).unwrap_or_default(),
            _ => return true,
        };
        inherited
            .iter()
            .filter(|(name, _)| !replaced.contains(&name.as_str()))
            .all(|(name, found)| {
                declared
                    .iter()
                    .any(|(n, at)| n == name && (!known(found) || compatible(found, at) && literals_fit(found, at)))
            })
    }

    /// Binds the names of a pattern with their types, and checks that a constructor in it is of the type it is
    /// matched against.
    fn pattern(&mut self, pattern: &Pattern, ty: Option<&Ty>) -> R<()> {
        // A value of a type parameter may be of any type, so no pattern that looks inside it can be relied on to apply.
        if let Some(ty) = ty.filter(|ty| is_opaque(ty)) {
            let what = match &pattern.kind {
                PatternKind::Array { .. } => Some("An array"),
                PatternKind::Record { .. } => Some("A record"),
                PatternKind::Ctor { name, .. } => Some(shown(name)),
                _ => None,
            };
            if let Some(what) = what {
                return fail(
                    pattern.pos,
                    format!("{} never matches a value of the type parameter {}", what, ty_text(ty)),
                );
            }
        }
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
            PatternKind::Wild => Ok(()),
            PatternKind::Lit(lit) => {
                let found = match lit {
                    Lit::Nat(t) | Lit::Int(t) | Lit::Float(t) => Fixed::Num(kind_of(t), true),
                    Lit::Str(_) => Fixed::Str,
                    Lit::Fenced(_) => return Ok(()),
                };
                let agreed = ty.and_then(fixed_of).is_none_or(|of| match (of, found) {
                    (Fixed::Num(k, lit), Fixed::Num(l, other)) => compatible_numbers(k, lit, l, other),
                    (of, found) => of == found,
                });
                match ty {
                    Some(ty) if !agreed => fail(
                        pattern.pos,
                        format!(
                            "{} never matches a value of {}",
                            capitalised(&found.describe()),
                            ty_text(ty)
                        ),
                    ),
                    _ => Ok(()),
                }
            }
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
                if let Some(ty) = ty.filter(|ty| !self.type_has_elements(ty)) {
                    return fail(
                        pattern.pos,
                        format!("An array never matches a value of {}", ty_text(ty)),
                    );
                }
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

/// What marks the name of the type that stands for a type parameter, which no name in a types file can start with.
const OPAQUE: char = '%';

/// The type of a value of a type parameter, which is checked as supporting only what every type does.
pub fn opaque_type(name: &str) -> Ty {
    Ty::Enum(format!("{}{}", OPAQUE, name), std::rc::Rc::new(Vec::new()))
}

fn is_opaque(ty: &Ty) -> bool {
    matches!(ty, Ty::Enum(name, _) if name.starts_with(OPAQUE))
}

/// The name that the types give the `Bool` of the prelude.
const BOOL: &str = "Bool@constructo.prelude";

fn bool_type() -> Ty {
    Ty::Enum(BOOL.to_string(), std::rc::Rc::new(Vec::new()))
}

/// What a type fixes about its values, in the terms of the untyped check.
fn fixed_of(ty: &Ty) -> Option<Fixed> {
    Some(match ty {
        Ty::Nat => Fixed::Num(NumKind::Nat, false),
        Ty::Int => Fixed::Num(NumKind::Int, false),
        Ty::Float => Fixed::Num(NumKind::Float, false),
        Ty::Str => Fixed::Str,
        Ty::Temporal(temporal) => Fixed::Temporal(article(*temporal)),
        Ty::Regex => Fixed::Regex,
        Ty::Array(_) => Fixed::Array,
        Ty::Record(_) => Fixed::Record,
        Ty::Enum(..) if is_opaque(ty) => Fixed::Opaque,
        Ty::Enum(name, _) if name == BOOL => Fixed::Bool,
        Ty::Enum(..) => Fixed::Ctor,
        _ => Fixed::Num(written(ty)?, true),
    })
}

/// Whether a type says anything about its values.
fn telling(ty: &Ty) -> bool {
    known(ty) || written(ty).is_some()
}

/// The type, with a written number taken to be of the kind that it is written as.
fn plain(ty: &Ty) -> Ty {
    written(ty).map_or_else(|| ty.clone(), number_type)
}

/// The type of a value that has just been built from its parts. A written number that is one of them has the kind that
/// it is written as from then on, unless another part or the declaration made it wider: `Some(1)` is an `Option<Nat>`
/// wherever it is used, since nothing in it asks for another kind. What is inside the parts was settled when they were
/// built.
fn enclosing(ty: Ty) -> Ty {
    use std::rc::Rc;
    match ty {
        Ty::Array(element) => Ty::Array(Rc::new(plain(&element))),
        Ty::Record(fields) => Ty::Record(Rc::new(fields.iter().map(|(n, t)| (n.clone(), plain(t))).collect())),
        Ty::Enum(name, args) => Ty::Enum(name, Rc::new(args.iter().map(plain).collect())),
        ty => ty,
    }
}

/// Whether the written numbers inside two types can each be of the kind that the other type has in its place.
fn literals_fit(a: &Ty, b: &Ty) -> bool {
    literals_fit_in(a, b, &mut Compared::default())
}

fn literals_fit_in<'t>(a: &'t Ty, b: &'t Ty, done: &mut Compared<'t>) -> bool {
    let number = |ty: &Ty| match ty {
        Ty::Nat => Some(NumKind::Nat),
        Ty::Int => Some(NumKind::Int),
        Ty::Float => Some(NumKind::Float),
        _ => None,
    };
    match (written(a), written(b)) {
        (Some(_), Some(_)) => true,
        (Some(k), None) => !known(b) || number(b).is_some_and(|l| compatible_numbers(k, true, l, false)),
        (None, Some(l)) => !known(a) || number(a).is_some_and(|k| compatible_numbers(k, false, l, true)),
        (None, None) if shared(a, b) || done.already(a, b) => true,
        (None, None) => match (a, b) {
            (Ty::Array(x), Ty::Array(y)) => literals_fit_in(x, y, done),
            (Ty::Record(xs), Ty::Record(ys)) => xs
                .iter()
                .all(|(n, x)| ys.iter().all(|(m, y)| n != m || literals_fit_in(x, y, done))),
            (Ty::Enum(_, xs), Ty::Enum(_, ys)) => xs.iter().zip(ys.iter()).all(|(x, y)| literals_fit_in(x, y, done)),
            _ => true,
        },
    }
}

/// Whether two types are the same because they share their parts. Such types are not looked into, since a type such as
/// that of `Two(x, x)`, nested through the patterns of a `match`, would double the work at each level.
fn shared(a: &Ty, b: &Ty) -> bool {
    use std::rc::Rc;
    match (a, b) {
        (Ty::Array(x), Ty::Array(y)) => Rc::ptr_eq(x, y),
        (Ty::Record(x), Ty::Record(y)) => Rc::ptr_eq(x, y),
        (Ty::Enum(n, x), Ty::Enum(m, y)) => n == m && Rc::ptr_eq(x, y),
        _ => false,
    }
}

/// Whether two types are the same, written numbers included.
fn identical(a: &Ty, b: &Ty) -> bool {
    identical_parts(a, b, &mut Compared::default())
}

fn identical_parts<'t>(a: &'t Ty, b: &'t Ty, done: &mut Compared<'t>) -> bool {
    match (a, b) {
        _ if shared(a, b) || done.already(a, b) => true,
        (Ty::Array(x), Ty::Array(y)) => identical_parts(x, y, done),
        (Ty::Record(xs), Ty::Record(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys.iter())
                    .all(|((n, x), (m, y))| n == m && identical_parts(x, y, done))
        }
        (Ty::Enum(n, xs), Ty::Enum(m, ys)) => {
            n == m && xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| identical_parts(x, y, done))
        }
        _ => written(a).map_or_else(|| same(a, b), |kind| written(b) == Some(kind)),
    }
}

/// The type that has room for the values of two types: a written number takes the kind of a number that it meets, and
/// of two written numbers the wider kind is kept. An open type gives way to the other. There is none if numbers of
/// different kinds meet, even inside the types, since what is known of a branch has to hold whichever is taken.
fn merge(a: &Ty, b: &Ty) -> Option<Ty> {
    merge_parts(a, b, &mut HashMap::new())
}

/// Merges two types as `merge` does. `done` has the pairs of shared parts so far.
fn merge_parts<'t>(a: &'t Ty, b: &'t Ty, done: &mut HashMap<SharedPair<'t>, Ty>) -> Option<Ty> {
    use std::rc::Rc;
    if is_open(a) {
        return Some(b.clone());
    }
    if is_open(b) || shared(a, b) {
        return Some(a.clone());
    }
    let pair = shared_pair(a, b);
    if let Some(merged) = pair.and_then(|pair| done.get(&pair)) {
        return Some(merged.clone());
    }
    let number = |ty: &Ty| matches!(ty, Ty::Nat | Ty::Int | Ty::Float);
    let merged = match (written(a), written(b)) {
        (Some(x), Some(y)) => Some(written_type(if widens(x, y) { y } else { x })),
        (Some(_), None) => (number(b) && literals_fit(a, b)).then(|| b.clone()),
        (None, Some(_)) => (number(a) && literals_fit(a, b)).then(|| a.clone()),
        (None, None) => match (a, b) {
            (Ty::Array(x), Ty::Array(y)) => Some(Ty::Array(Rc::new(merge_parts(x, y, done)?))),
            (Ty::Record(xs), Ty::Record(ys)) if xs.len() == ys.len() => {
                let fields = xs
                    .iter()
                    .zip(ys.iter())
                    .map(|((n, x), (m, y))| (n == m).then(|| merge_parts(x, y, done))?.map(|ty| (n.clone(), ty)))
                    .collect::<Option<Vec<_>>>()?;
                Some(Ty::Record(Rc::new(fields)))
            }
            (Ty::Enum(n, xs), Ty::Enum(m, ys)) if n == m && xs.len() == ys.len() => {
                let args = xs
                    .iter()
                    .zip(ys.iter())
                    .map(|(x, y)| merge_parts(x, y, done))
                    .collect::<Option<Vec<_>>>()?;
                Some(Ty::Enum(n.clone(), Rc::new(args)))
            }
            _ => same(a, b).then(|| a.clone()),
        },
    }?;
    if let Some(pair) = pair {
        done.insert(pair, merged.clone());
    }
    Some(merged)
}

/// The type of the result of arithmetic: that of an operand that is a value, or else the wider of the written kinds, if
/// both operands are written numbers.
fn arithmetic_type(a: (&Expr, &Option<Ty>), b: (&Expr, &Option<Ty>)) -> Option<Ty> {
    let value = [a.1, b.1].into_iter().flatten().find(|ty| written(ty).is_none());
    if let Some(ty) = value {
        return Some(ty.clone());
    }
    let kind = |(expr, ty): (&Expr, &Option<Ty>)| match ty {
        Some(ty) => written(ty),
        None => literal_number(expr),
    };
    if a.1.is_none() && b.1.is_none() {
        return None;
    }
    merge(&written_type(kind(a)?), &written_type(kind(b)?))
}

/// The kind of a number that the expression writes, which adapts to the kind that it meets: a literal, its negation, or
/// arithmetic on literals.
fn literal_number(expr: &Expr) -> Option<NumKind> {
    match &expr.kind {
        ExprKind::Lit(Lit::Nat(t) | Lit::Int(t) | Lit::Float(t)) => Some(kind_of(t)),
        ExprKind::Unary(UnOp::Neg, operand) => literal_number(operand).map(|k| match k {
            NumKind::Nat => NumKind::Int,
            k => k,
        }),
        ExprKind::Binary(op, a, b) if op.is_arithmetic() => {
            let (a, b) = (literal_number(a)?, literal_number(b)?);
            Some(if widens(a, b) { b } else { a })
        }
        _ => None,
    }
}

/// What is fixed of the value of an expression, by its type where that is known and otherwise by how it is written.
fn fixed(expr: &Expr, ty: &Option<Ty>) -> Option<Fixed> {
    if let Some(ty) = ty {
        return fixed_of(ty);
    }
    if let Some(kind) = literal_number(expr) {
        return Some(Fixed::Num(kind, true));
    }
    match &expr.kind {
        ExprKind::Lit(Lit::Str(_)) => Some(Fixed::Str),
        ExprKind::Record { .. } => Some(Fixed::Record),
        ExprKind::Array(_) => Some(Fixed::Array),
        _ => None,
    }
}

/// What is said of a value in a message.
fn a_value(expr: &Expr, ty: &Option<Ty>) -> String {
    match ty {
        Some(ty) if is_opaque(ty) => format!("a value of the type parameter {}", ty_text(ty)),
        // A types file may declare a `Bool` of its own, and to call its value one of `Bool` would mislead.
        Some(ty @ Ty::Enum(..)) if fixed_of(ty) == Some(Fixed::Ctor) && ty_text(ty) == "Bool" => {
            "a value of a Bool that is not the prelude's".to_string()
        }
        Some(ty @ Ty::Enum(..)) if fixed_of(ty) == Some(Fixed::Ctor) => {
            // The type arguments are shown if anything is known of them.
            let telling = matches!(ty, Ty::Enum(_, args) if args.iter().any(telling));
            format!("a value of {}", if telling { full_text(ty) } else { ty_text(ty) })
        }
        _ => fixed(expr, ty).map_or_else(|| "a value".to_string(), Fixed::describe),
    }
}

/// What is said of a value in a message in which only what is inside its type is wrong.
fn in_full(expr: &Expr, ty: &Option<Ty>) -> String {
    match ty {
        Some(ty @ (Ty::Array(_) | Ty::Record(_))) => format!("a value of {}", full_text(ty)),
        _ => a_value(expr, ty),
    }
}

/// Refuses two values that cannot be compared for equality. They are refused as `together` refuses them, and also
/// where they hold numbers of different kinds in the same place, as a `[Nat]` and a `[Float]` do, or a written `[2.5]`
/// and a `[Nat]`: a number widens where a value is built or branches are joined, but the numbers of two values from
/// the data are not widened to compare them.
fn equated(said: &str, pos: Pos, a: (&Expr, &Option<Ty>), b: (&Expr, &Option<Ty>)) -> R<()> {
    together(said, pos, a, b)?;
    let (Some(x), Some(y)) = (a.1, b.1) else {
        return Ok(());
    };
    let Some((k, l)) = unlike_numbers(x, y) else {
        if literals_fit(x, y) {
            return Ok(());
        }
        let (first, second) = (full_text(x), full_text(y));
        return fail(
            pos,
            format!("{} {} and {}, which have no common type", said, first, second),
        );
    };
    let (first, second) = (ty_text(x), ty_text(y));
    let what = if first == second {
        // Two types of one name, such as two `Option`s, differ only in what is inside them.
        format!(
            "values that hold {} and {} in the same place",
            with_article(&ty_text(&number_type(k))),
            with_article(&ty_text(&number_type(l)))
        )
    } else {
        format!("{} and {}", first, second)
    };
    fail(pos, format!("{} {}, which have no common type", said, what))
}

/// The kinds of the first two numbers that are in the same place inside two types and are of different kinds. A written
/// number is not one of them, since it adapts.
fn unlike_numbers(a: &Ty, b: &Ty) -> Option<(NumKind, NumKind)> {
    unlike_numbers_in(a, b, &mut Compared::default())
}

fn unlike_numbers_in<'t>(a: &'t Ty, b: &'t Ty, done: &mut Compared<'t>) -> Option<(NumKind, NumKind)> {
    let number = |ty: &Ty| match ty {
        Ty::Nat => Some(NumKind::Nat),
        Ty::Int => Some(NumKind::Int),
        Ty::Float => Some(NumKind::Float),
        _ => None,
    };
    match (a, b) {
        _ if shared(a, b) || done.already(a, b) => None,
        (Ty::Array(x), Ty::Array(y)) => unlike_numbers_in(x, y, done),
        (Ty::Record(xs), Ty::Record(ys)) => xs.iter().find_map(|(n, x)| {
            let (_, y) = ys.iter().find(|(m, _)| n == m)?;
            unlike_numbers_in(x, y, done)
        }),
        (Ty::Enum(_, xs), Ty::Enum(_, ys)) => xs
            .iter()
            .zip(ys.iter())
            .find_map(|(x, y)| unlike_numbers_in(x, y, done)),
        _ => number(a).zip(number(b)).filter(|(k, l)| k != l),
    }
}

/// Refuses two values that no comparison, arithmetic or set of branches can have together. Numbers are strict, though a
/// literal adapts. A value of which nothing is fixed goes with anything.
fn together(said: &str, pos: Pos, a: (&Expr, &Option<Ty>), b: (&Expr, &Option<Ty>)) -> R<()> {
    let (Some(x), Some(y)) = (fixed(a.0, a.1), fixed(b.0, b.1)) else {
        return Ok(());
    };
    let agreed = match (x, y) {
        (Fixed::Num(k, lit), Fixed::Num(l, other)) => compatible_numbers(k, lit, l, other),
        (Fixed::Bool, Fixed::Bool) => true,
        _ => {
            x == y
                && match (a.1, b.1) {
                    // The numbers inside two values widen, whether or not they are written.
                    (Some(a), Some(b)) => unites(a, b),
                    _ => true,
                }
        }
    };
    if agreed {
        return Ok(());
    }
    let (mut first, mut second) = (a_value(a.0, a.1), a_value(b.0, b.1));
    // Two records or two arrays are described alike, so their types are what tells them apart.
    if let (true, Some(x), Some(y)) = (first == second, a.1, b.1) {
        (first, second) = (full_text(x), full_text(y));
    }
    fail(
        pos,
        format!("{} {} and {}, which have no common type", said, first, second),
    )
}

/// Refuses two values that do not go together, each with its type if that is known, in a message that starts with what
/// is said of them.
type Refuse = fn(&str, Pos, (&Expr, &Option<Ty>), (&Expr, &Option<Ty>)) -> R<()>;

/// Refuses branches of an `if`, arms of a `match` or elements of an array of which any two have no type together, at
/// the later of the two, as `refuse` finds. That is `together` for the elements of an array, inside which a number
/// widens, and `equated` for branches: only one is taken, and the numbers inside it stay as they are. Every pair has to
/// agree, since a literal adapts to a type that another literal does not. One that is like an earlier one is not kept
/// to compare with, so that a long array of like elements is not compared pair by pair.
fn agreeing(said: &str, found: &[(&Expr, Option<Ty>)], refuse: Refuse) -> R<()> {
    let mut unlike: Vec<(&Expr, &Option<Ty>)> = Vec::new();
    for (expr, ty) in found {
        let Some(kind) = fixed(expr, ty) else {
            continue;
        };
        for (earlier, earlier_ty) in &unlike {
            refuse(said, expr.pos, (earlier, earlier_ty), (expr, ty))?;
        }
        let alike = |(e, t): &(&Expr, &Option<Ty>)| {
            fixed(e, t) == Some(kind)
                && match (t, ty) {
                    (Some(a), Some(b)) => identical(a, b),
                    (a, b) => a.is_none() && b.is_none(),
                }
        };
        if !unlike.iter().any(alike) {
            unlike.push((expr, ty));
        }
    }
    Ok(())
}

/// Refuses a value that is shown not to be of a kind that is wanted.
fn wanted(what: &str, needs: &str, expr: &Expr, ty: &Option<Ty>, allowed: impl Fn(Fixed) -> bool) -> R<()> {
    match fixed(expr, ty) {
        Some(found) if !allowed(found) => fail(
            expr.pos,
            format!("{} needs {}, and this is {}", what, needs, a_value(expr, ty)),
        ),
        _ => Ok(()),
    }
}

fn a_bool(what: &str, expr: &Expr, ty: &Option<Ty>) -> R<()> {
    wanted(what, "a Bool", expr, ty, |f| f == Fixed::Bool)
}

fn a_nat(what: &str, expr: &Expr, ty: &Option<Ty>) -> R<()> {
    wanted(what, "a Nat", expr, ty, |f| matches!(f, Fixed::Num(NumKind::Nat, _)))
}

/// The type that the branches of an `if` or a `match` have together, if every one of them
/// has a type or is a written number, and the types merge. Otherwise there is no type, as when one widens to another.
fn branch_type(branches: &[(&Expr, Option<Ty>)]) -> Option<Ty> {
    let mut types = branches
        .iter()
        .map(|(expr, ty)| ty.clone().or_else(|| literal_number(expr).map(written_type)));
    let first = types.next()??;
    types.try_fold(first, |all, ty| merge(&all, &ty?))
}

/// The type of the elements of an array that the query writes, if every one of them has a type or is a written number.
/// Numbers of different kinds inside them widen, so that it is the type that the array has as the query runs.
fn element_type(elements: &[(&Expr, Option<Ty>)]) -> Option<Ty> {
    let mut common = Agreement::default();
    for (expr, ty) in elements {
        let ty = ty.clone().or_else(|| literal_number(expr).map(written_type))?;
        // The elements have been found to agree.
        common.add(&ty).ok()?;
    }
    Some(common.finish())
}

/// Refuses a value that `<` and `in` do not compare: they compare numbers, strings, and dates and times.
fn ordered(symbol: &str, expr: &Expr, ty: &Option<Ty>) -> R<()> {
    match fixed(expr, ty) {
        Some(f) if !matches!(f, Fixed::Num(..) | Fixed::Str | Fixed::Temporal(_)) => fail(
            expr.pos,
            format!(
                "{} compares numbers, strings, dates or times, and this is {}",
                symbol,
                a_value(expr, ty)
            ),
        ),
        _ => Ok(()),
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(chars)
        .collect()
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
    match ty.as_ref().map(plain) {
        Some(Ty::Float) => fail(
            bound.pos,
            "A Float range cannot be iterated; use in or contains to ask whether a value is inside it",
        ),
        Some(ty) if !matches!(ty, Ty::Nat | Ty::Int) => fail(
            bound.pos,
            format!(
                "Only a range of whole numbers can be iterated, and this is {}",
                ty_text(&ty)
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

/// Whether a type is the `Option` of the prelude, and not one of that name that a types file declares.
fn is_option(name: &str) -> bool {
    name == OPTION
}

fn same(a: &Ty, b: &Ty) -> bool {
    agree(a, b, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{parse_file, Experimental};

    /// Checks a query on a value of the type parameter `T`, which is all that is known of it.
    fn on_a_parameter(query: &str) -> R<()> {
        let parsed = parse_file("enum E = E;", Experimental::default())
            .1
            .expect("the types parse");
        let types = Types::from_parsed(&[parsed], &crate::typecheck::Env::new([], []));
        let expr = super::super::prepare(query, true)?;
        check_typed(&expr, &types, Some(&opaque_type("T")))
    }

    #[test]
    fn a_written_number_is_a_number_wherever_it_is_taken() {
        let types = Types::from_parsed(&[], &crate::typecheck::Env::new([], []));
        let check = |query: &str, of: Ty| {
            let expr = super::super::prepare(query, true)?;
            check_typed(&expr, &types, Some(&of))
        };
        for query in [
            "#values.map(|x| [1] == [\"a\"])",
            "#values.map(|x| [1].contains(\"a\"))",
            "#values.map(|x| [x] == [1])",
            "#values.map(|x| [1].contains(x))",
            "#values.map(|x| [[1]].contains([x]))",
            "#values.map(|x| [1].iter().any(|n| n == \"a\"))",
            "#values.map(|x| [1][0] == x)",
            "#values.map(|x| [1, 2].iter().map(|n| n + 1).collect() == [x])",
            "#values.map(|x| [x].iter().map(|n| 1).collect() == [x])",
            "#values.map(|x| { a: 1 } == { a: x })",
            "#values.map(|x| match 1 with n => n == x endmatch)",
            "#values.map(|x| matches!(1, n if n == x))",
            "#values.map(|x| (if true then [1] else [2] endif) == [x])",
        ] {
            assert!(check(query, Ty::Str).is_err(), "{query}");
        }
        for (query, of) in [
            ("#values.map(|x| [x] == [1])", Ty::Nat),
            ("#values.map(|x| [1.0] == [x])", Ty::Float),
            ("#values.map(|x| [[1], [x]])", Ty::Float),
            ("#values.map(|x| [1, x, -2])", Ty::Int),
            ("#values.map(|x| [[1], [2.5], [-1]].contains([x]))", Ty::Float),
            ("#values.map(|x| [1, x].iter().any(|n| n + x > 0.5))", Ty::Float),
            ("#values.map(|x| x == 1)", Ty::Float),
            ("#values.map(|x| 1 in [x])", Ty::Float),
            ("#values.map(|x| [x].iter().any(|n| n == [0, 1][1]))", Ty::Nat),
            ("#values.map(|x| (0..[3][0]).iter().map(|n| n + x).collect())", Ty::Nat),
            ("#values.map(|x| { a: 1 }.update(|r| r.a += 1))", Ty::Nat),
            ("#values.map(|x| -[1][0] == x)", Ty::Int),
        ] {
            check(query, of).unwrap_or_else(|e| panic!("{query}: {e}"));
        }
        // A number in a value that is built has the kind that it is written as, since nothing there asks for another.
        for query in [
            "#values.map(|x| [1] == [x])",
            "#values.map(|x| { a: 1 } == { a: x })",
            "#values.map(|x| x in [1, 2])",
            "#values.map(|x| [1].contains(x))",
            "#values.map(|x| [1][0] + x)",
            "#values.map(|x| [1].iter().any(|n| n + x > 0.5))",
            "#values.map(|x| match [1] with [n] => n == x, _ => false endmatch)",
        ] {
            assert!(check(query, Ty::Float).is_err(), "{query}");
        }
    }

    #[test]
    fn a_type_that_is_called_bool_or_option_is_not_that_of_the_prelude() {
        let parsed = parse_file(
            "enum Bool = Yes, No; enum Option<T> = Nope, Yep(T); enum E = E(b: Bool, o: Option<Nat>);",
            Experimental::default(),
        )
        .1
        .expect("the types parse");
        let types = Types::from_parsed(&[parsed], &crate::typecheck::Env::new([], []));
        let of = Ty::Enum("E".to_string(), std::rc::Rc::new(Vec::new()));
        for query in [
            "#values.filter(|e| e.b)",
            "#values.map(|e| not(e.b))",
            "#values.map(|e| e.b == true)",
            "#values.map(|e| e.update(|e| e.b = true))",
            "#values.map(|e| e.o.is_some())",
            "#values.map(|e| e.o.unwrap_or(0))",
        ] {
            let expr = super::super::prepare(query, true).expect("the query parses");
            assert!(check_typed(&expr, &types, Some(&of)).is_err(), "{query}");
        }
    }

    #[test]
    fn only_what_may_have_elements_is_indexed_or_searched() {
        let parsed = parse_file(
            "enum S = P { a: Nat }; enum M = A[Nat], B; enum E = E(n: Nat, r: { a: Nat }, s: S, m: M);",
            Experimental::default(),
        )
        .1
        .expect("the types parse");
        let types = Types::from_parsed(&[parsed], &crate::typecheck::Env::new([], []));
        let of = Ty::Enum("E".to_string(), std::rc::Rc::new(Vec::new()));
        let check = |query: &str| {
            let expr = super::super::prepare(query, true).expect("the query parses");
            check_typed(&expr, &types, Some(&of))
        };
        for query in [
            "#values.map(|e| e.n in e.r)",
            "#values.map(|e| e.n in e.s)",
            "#values.map(|e| e.r[0])",
            "#values.map(|e| e.s[0])",
            "#values.map(|e| match e.r with [a] => a, _ => 0 endmatch)",
            "#values.map(|e| match e.s with [a] => a, _ => 0 endmatch)",
        ] {
            assert!(check(query).is_err(), "{query}");
        }
        for query in ["#values.map(|e| e.n in e.m)", "#values.map(|e| e.m[0])"] {
            check(query).unwrap_or_else(|e| panic!("{query}: {e}"));
        }
    }

    #[test]
    fn flat_map_takes_a_constructor_with_an_array_for_its_body() {
        let parsed = parse_file(
            "enum Ns = Ns[Nat]; enum P = P(Nat); enum T = Leaf, Node[T];",
            Experimental::default(),
        )
        .1
        .expect("the types parse");
        let types = Types::from_parsed(&[parsed], &crate::typecheck::Env::new([], []));
        let check = |query: &str, of: &str| {
            let expr = super::super::prepare(query, true)?;
            let of = Ty::Enum(of.to_string(), std::rc::Rc::new(Vec::new()));
            check_typed(&expr, &types, Some(&of))
        };
        for query in [
            "#values.flat_map(|xs| xs)",
            "#values.flat_map(|xs| Ns[1])",
            "#values.flat_map(|xs| if true then Ns[1] else xs endif)",
        ] {
            check(query, "Ns").unwrap_or_else(|e| panic!("{query}: {e}"));
        }
        assert!(check("#values.flat_map(|p| p)", "P").is_err());
        // The closure of walk_match may give the children in a constructor too.
        let walk = "#values.walk_match(|n| match n with Node[c @ ..] => Node[], _ => Node[] endmatch)";
        check(walk, "T").unwrap_or_else(|e| panic!("{e}"));
        assert!(check("#values.flat_map(|p| P(1))", "P").is_err());
    }

    #[test]
    fn numbers_of_different_kinds_inside_values_are_not_compared() {
        let parsed = parse_file(
            "enum Box<T> = Box(T); enum E = E(n: Nat, ns: [Nat], fs: [Float], r: { a: Nat }, s: { a: Float }, \
             o: Box<Nat>, p: Box<Float>);",
            Experimental::default(),
        )
        .1
        .expect("the types parse");
        let types = Types::from_parsed(&[parsed], &crate::typecheck::Env::new([], []));
        let of = Ty::Enum("E".to_string(), std::rc::Rc::new(Vec::new()));
        let check = |query: &str| {
            let expr = super::super::prepare(query, true)?;
            check_typed(&expr, &types, Some(&of))
        };
        for query in [
            "#values.map(|e| e.ns == e.fs)",
            "#values.map(|e| e.ns != e.fs)",
            "#values.map(|e| e.ns in [e.fs])",
            "#values.map(|e| [e.fs].contains(e.ns))",
            "#values.map(|e| [e.ns] == [e.fs])",
            "#values.map(|e| e.r == e.s)",
            "#values.map(|e| e.o == e.p)",
            "#values.map(|e| e.fs == [e.n])",
            "#values.map(|e| e.fs == [1])",
            "#values.map(|e| e.s == { a: 1 })",
            "#values.map(|e| Box(1) == e.p)",
            "#values.map(|e| if true then e.ns else e.fs endif)",
        ] {
            assert!(check(query).is_err(), "{query}");
        }
        for query in [
            "#values.map(|e| e.ns == e.ns)",
            "#values.map(|e| e.fs == [1.0])",
            "#values.map(|e| e.s == { a: 1.0 })",
            "#values.map(|e| Box(1) == e.o)",
            // A place that is declared to hold a wider number asks for it.
            "#values.map(|e| e.update(|e| e.p = Box(1)))",
            "#values.map(|e| e.update(|e| e.fs = [1]))",
            "#values.map(|e| [e.fs, [1]].contains([2.5]))",
        ] {
            check(query).unwrap_or_else(|e| panic!("{query}: {e}"));
        }
    }

    #[test]
    fn a_value_of_a_type_parameter_supports_only_what_every_type_does() {
        for query in [
            "#values.map(|x| x)",
            "#values.map(|x| x == x)",
            "#values.map(|x| x != x)",
            "#values.map(|x| x in [x, x])",
        ] {
            on_a_parameter(query).unwrap_or_else(|e| panic!("{query}: {e}"));
        }
        for (query, expected) in [
            ("#values.map(|x| x < x)", "< compares numbers"),
            ("#values.map(|x| x + x)", "+ needs numbers"),
            ("#values.map(|x| x == 1)", "no common type"),
            ("#values.map(|x| !x)", "! needs a Bool"),
            ("#values.map(|x| x.name)", "has no field name"),
            ("#values.map(|x| x.len())", "has no method len"),
            ("#values.map(|x| x[0])", "An index needs an array"),
        ] {
            let error = on_a_parameter(query).expect_err(query).to_string();
            assert!(error.contains(expected), "{query}: {error}");
            assert!(error.contains("type parameter"), "{query}: {error}");
        }
    }
}
