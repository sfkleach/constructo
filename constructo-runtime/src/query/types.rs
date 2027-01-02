//! What a typed query knows of the types: the declarations, owned so that they outlive the check that read them, and
//! the type of each value as far as it can be worked out from them. A typed query uses them to find a named argument
//! that was given by position, the default of one that was left out, the value of a const, and the kind of a number
//! that the types widen, as `5` in a `Float` field is a `Float`.

use super::check::widens;
use super::syntax::NumKind;
use crate::ast::{Argument, ConstDecl, EnumDecl, Member, TaggedBody, Type, Value, ValueKind, Variant, VariantBody};
use crate::diagnostics::Pos;
use crate::limits::MAX_DEPTH;
use crate::parser::Parsed;
use crate::temporal;
use crate::typing::{fill, instantiate, instantiate_fields, TemporalType, Ty};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// What the gathering of the declarations asks of the check that read them.
pub trait ConstScope {
    /// The most nodes that the default value of an omitted argument or field may have.
    fn default_limit(&self) -> usize;

    /// The inferred type of a const that was declared without one, with the number of types that it leaves open.
    fn inferred(&self, name: &str) -> Option<(&Ty, usize)>;
}

/// The declarations of a run, owned.
pub struct Types {
    ctors: HashMap<String, (Rc<EnumDecl>, usize)>,
    enums: HashMap<String, Rc<EnumDecl>>,
    consts: HashMap<String, (Value, Option<Ty>)>,
    default_limit: usize,
}

/// A type that is not known, such as an argument of an enum that is not known from the value alone. There may be a
/// value of the type, so the type must not be taken to be whatever is found elsewhere.
pub fn unknown() -> Ty {
    Ty::Param("?".to_string())
}

/// The name of the open type, which no type parameter in a types file can have.
const OPEN: &str = "*";

/// A type that nothing fixes, such as the `T` of `None` or `[]`. There is no value of the type, so any type suits it.
/// It is not a known type either.
pub fn open() -> Ty {
    Ty::Param(OPEN.to_string())
}

/// Whether a type is the open type.
pub fn is_open(ty: &Ty) -> bool {
    matches!(ty, Ty::Param(name) if name == OPEN)
}

/// The name of the type that is not known of a value that an `update` has not touched.
const UNTOUCHED: &str = "?=";

/// A type in which what is not known is marked as that of a value that an `update` does not touch. Two such values were
/// together before, so only a new value beside them leaves any doubt.
pub fn untouched(ty: &Ty) -> Ty {
    with_unknown(ty, &Ty::Param(UNTOUCHED.to_string()))
}

/// A type without the marks of `untouched`.
pub fn unmarked(ty: &Ty) -> Ty {
    with_unknown(ty, &unknown())
}

/// The type of a const that is met where the type is not known. What is around it may have widened its numbers, as the
/// `2.5` does in `[one, 2.5]`, or fixed what its own value leaves open, so neither is known.
pub fn widenable(ty: &Ty) -> Ty {
    let replaced = |ty: &Ty| matches!(ty, Ty::Nat | Ty::Int) || is_open(ty);
    replace(ty, &replaced, &unknown(), &mut HashMap::new())
}

/// What tells apart the types whose parts are shared: where the parts are kept, and the name of an enum. A type such as
/// `{ a: T, b: T }`, nested, is small as it is kept but doubles at each level if it is written out, so a walk of a type
/// must take each shared part only once.
pub type Shared<'t> = (*const (), &'t str);

/// The pairs of shared parts that a walk of two types has compared and found nothing wrong with. A walk that finds
/// something wrong ends there, so a pair that is met again needs no second look.
#[derive(Default)]
pub struct Compared<'t>(HashSet<SharedPair<'t>>);

impl<'t> Compared<'t> {
    /// Whether the parts of the two types have been compared, or are the same ones, and if not, notes that they are.
    pub fn already(&mut self, a: &'t Ty, b: &'t Ty) -> bool {
        shared_pair(a, b).is_some_and(|pair| !self.0.insert(pair))
    }
}

/// The parts of a type, if it has any, and whether they are shared with another type.
fn parts(ty: &Ty) -> Option<(Shared<'_>, bool)> {
    match ty {
        Ty::Array(element) => Some(((Rc::as_ptr(element).cast(), ""), Rc::strong_count(element) > 1)),
        Ty::Record(fields) => Some(((Rc::as_ptr(fields).cast(), ""), Rc::strong_count(fields) > 1)),
        Ty::Enum(name, args) => Some(((Rc::as_ptr(args).cast(), name), Rc::strong_count(args) > 1)),
        _ => None,
    }
}

/// The parts of a type, if they are shared with another type. Parts that are not shared can only be met once.
fn shared_parts(ty: &Ty) -> Option<Shared<'_>> {
    parts(ty).filter(|(_, shared)| *shared).map(|(parts, _)| parts)
}

/// The parts of two types that are walked together.
pub type SharedPair<'t> = (Shared<'t>, Shared<'t>);

/// The parts of two types that are walked together, if those of either are shared.
pub fn shared_pair<'t>(a: &'t Ty, b: &'t Ty) -> Option<SharedPair<'t>> {
    let ((a, a_shared), (b, b_shared)) = (parts(a)?, parts(b)?);
    (a_shared || b_shared).then_some((a, b))
}

/// A type with each part that is not known, as opposed to open, made `with`.
fn with_unknown(ty: &Ty, with: &Ty) -> Ty {
    replace(ty, &vague, with, &mut HashMap::new())
}

/// A type with each part that is `replaced` made `with`. `done` has the shared parts so far.
fn replace<'t>(ty: &'t Ty, replaced: &dyn Fn(&Ty) -> bool, with: &Ty, done: &mut HashMap<Shared<'t>, Ty>) -> Ty {
    let shared = shared_parts(ty);
    if let Some(made) = shared.and_then(|shared| done.get(&shared)) {
        return made.clone();
    }
    let made = match ty {
        Ty::Array(element) => Ty::Array(Rc::new(replace(element, replaced, with, done))),
        Ty::Record(fields) => {
            let field = |(name, ty): &'t (String, Ty)| (name.clone(), replace(ty, replaced, with, done));
            Ty::Record(Rc::new(fields.iter().map(field).collect()))
        }
        Ty::Enum(name, args) if !args.is_empty() => {
            let args = args.iter().map(|arg| replace(arg, replaced, with, done)).collect();
            Ty::Enum(name.clone(), Rc::new(args))
        }
        ty if replaced(ty) => with.clone(),
        ty => ty.clone(),
    };
    if let Some(shared) = shared {
        done.insert(shared, made.clone());
    }
    made
}

/// Whether a type has a part that is not known, and that is not marked as `untouched`. `done` has the shared parts that
/// were found to have none.
fn doubtful<'t>(ty: &'t Ty, done: &mut HashSet<Shared<'t>>) -> bool {
    if let Some(shared) = shared_parts(ty) {
        if !done.insert(shared) {
            return false;
        }
    }
    match ty {
        Ty::Array(element) => doubtful(element, done),
        Ty::Record(fields) => fields.iter().any(|(_, ty)| doubtful(ty, done)),
        Ty::Enum(_, args) => args.iter().any(|arg| doubtful(arg, done)),
        ty => vague(ty) && !marked(ty),
    }
}

/// Whether a type is one that is not known, marked as `untouched`.
fn marked(ty: &Ty) -> bool {
    matches!(ty, Ty::Param(name) if name == UNTOUCHED)
}

/// Whether a type is not known, though there is a value of it: it is not open, nor that of a written number.
pub fn vague(ty: &Ty) -> bool {
    !known(ty) && !is_open(ty) && written(ty).is_none()
}

/// The type of a value of which the type is not known, as far as the value tells without a look at what is inside it.
/// A number tells only that it is a `Float`, if it is written as one: a `1` may be one too. `tagged` gives the type of
/// a constructor or a const.
pub fn outline(value: &Value, tagged: impl FnOnce(&str) -> Ty) -> Ty {
    match &value.kind {
        ValueKind::Str(_) => Ty::Str,
        ValueKind::Regex(_) => Ty::Regex,
        ValueKind::Float(_) => Ty::Float,
        ValueKind::Nat(_) | ValueKind::Int(_) => unknown(),
        ValueKind::Array(_) => Ty::Array(Rc::new(unknown())),
        ValueKind::Record(members) => {
            let fields = members.iter().map(|m| (m.name.clone(), unknown())).collect();
            Ty::Record(Rc::new(fields))
        }
        ValueKind::Tagged { name, .. } => tagged(name),
        kind => TemporalType::of(kind).map_or_else(unknown, Ty::Temporal),
    }
}

/// The type of the numbers of a kind.
pub fn number_type(kind: NumKind) -> Ty {
    match kind {
        NumKind::Nat => Ty::Nat,
        NumKind::Int => Ty::Int,
        NumKind::Float => Ty::Float,
    }
}

/// The type of a number that is written, whose kind adapts to the one that it meets. It is kept as a parameter, which
/// counts as a type that is not known wherever the kind does not matter. No name in a types file can start with `#`.
pub fn written_type(kind: NumKind) -> Ty {
    Ty::Param(format!("#{}", type_name(&number_type(kind))))
}

/// The kind of a written number, if the type is that of one.
pub fn written(ty: &Ty) -> Option<NumKind> {
    match ty {
        Ty::Param(name) => match name.as_str() {
            "#Nat" => Some(NumKind::Nat),
            "#Int" => Some(NumKind::Int),
            "#Float" => Some(NumKind::Float),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a type is known, as opposed to a variable or a parameter.
pub fn known(ty: &Ty) -> bool {
    !matches!(ty, Ty::Var(_) | Ty::Param(_) | Ty::Gen(_))
}

/// Why the default value of a type was not built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unbuilt {
    /// It has more nodes than the limit.
    TooLarge,
    /// Its values are nested more deeply than the parser reads.
    TooDeep,
    /// The type has no default, which the message says.
    None(String),
}

impl Types {
    /// Gathers the declarations of the types files, with the types of the consts from the environment that checked
    /// them.
    pub fn from_parsed(parsed: &[Parsed], env: &dyn ConstScope) -> Types {
        let mut types = Types {
            ctors: HashMap::new(),
            enums: HashMap::new(),
            consts: HashMap::new(),
            default_limit: env.default_limit(),
        };
        for file in parsed {
            let Parsed::Types(file) = file else { continue };
            for decl in &file.enums {
                let decl = Rc::new(decl.clone());
                for (index, variant) in decl.variants.iter().enumerate() {
                    types.ctors.entry(variant.name.clone()).or_insert((decl.clone(), index));
                }
                types.enums.entry(decl.name.clone()).or_insert(decl);
            }
            for constant in &file.consts {
                let ty = const_type(constant, env);
                types
                    .consts
                    .entry(constant.name.clone())
                    .or_insert((constant.value.clone(), ty));
            }
        }
        types
    }

    /// Sets the most nodes that the default value of an omitted argument or field may have.
    pub fn set_default_limit(&mut self, limit: usize) {
        self.default_limit = limit;
    }

    /// The constructor with the canonical name, with the enum that declares it. The evaluator names the constructors of
    /// an `Option` that it makes without their project.
    pub fn ctor(&self, name: &str) -> Option<(&EnumDecl, &Variant)> {
        let (decl, index) = self.ctors.get(name).or_else(|| match name {
            "Some" => self.ctors.get("Some@constructo.prelude"),
            "None" => self.ctors.get("None@constructo.prelude"),
            _ => None,
        })?;
        Some((&**decl, &decl.variants[*index]))
    }

    /// The value of a const and its type, if the name is a const.
    pub fn constant(&self, name: &str) -> Option<&(Value, Option<Ty>)> {
        self.consts.get(name)
    }

    /// The type of a value, as far as the value tells without a look at what is inside it.
    pub fn type_of(&self, value: &Value) -> Ty {
        outline(value, |name| match (self.ctor(name), self.constant(name)) {
            (Some((decl, _)), _) => {
                let args = decl.params.iter().map(|_| unknown()).collect();
                Ty::Enum(decl.name.clone(), Rc::new(args))
            }
            (None, Some((_, Some(ty)))) => ty.clone(),
            (None, _) => unknown(),
        })
    }

    /// The arguments of the enum that declares a constructor, from the type of a value of it if that is known.
    fn enum_args(decl: &EnumDecl, ty: Option<&Ty>) -> Vec<Ty> {
        match ty {
            Some(Ty::Enum(name, args)) if *name == decl.name && args.len() == decl.params.len() => args.to_vec(),
            _ => decl.params.iter().map(|_| unknown()).collect(),
        }
    }

    /// The types of the fields of a record, bare or as the body of a constructor, given the type of the value.
    pub fn record_fields(&self, value: &Value, ty: Option<&Ty>) -> Option<Vec<(String, Ty)>> {
        match (&value.kind, ty) {
            (ValueKind::Record(_), Some(Ty::Record(fields))) => Some(fields.to_vec()),
            (ValueKind::Tagged { name, .. }, _) => {
                let (decl, variant) = self.ctor(name)?;
                let VariantBody::Record(fields) = &variant.body else {
                    return None;
                };
                Some(instantiate_fields(fields, &decl.params, &Types::enum_args(decl, ty)))
            }
            _ => None,
        }
    }

    /// The fields of a constructor with a record body, with their types, given the type of a value of it.
    pub fn ctor_fields(&self, name: &str, ty: Option<&Ty>) -> Option<Vec<(String, Ty)>> {
        let (decl, variant) = self.ctor(name)?;
        let VariantBody::Record(fields) = &variant.body else {
            return None;
        };
        Some(instantiate_fields(fields, &decl.params, &Types::enum_args(decl, ty)))
    }

    /// The fields of a constructor that may be left out, with their types, given the type of a value of it. There are
    /// none for a constructor that is not declared, or that does not have a record body.
    pub fn optional_fields(&self, name: &str, ty: Option<&Ty>) -> Vec<(String, Ty)> {
        let Some((decl, variant)) = self.ctor(name) else {
            return Vec::new();
        };
        let VariantBody::Record(fields) = &variant.body else {
            return Vec::new();
        };
        let args = Types::enum_args(decl, ty);
        fields
            .iter()
            .filter(|f| f.optional)
            .map(|f| (f.name.clone(), instantiate(&f.ty, &decl.params, &args)))
            .collect()
    }

    /// The type of the elements of a constructor with an array body, given the type of a value of it.
    pub fn ctor_element(&self, name: &str, ty: Option<&Ty>) -> Option<Ty> {
        let (decl, variant) = self.ctor(name)?;
        let VariantBody::Array(element) = &variant.body else {
            return None;
        };
        Some(instantiate(element, &decl.params, &Types::enum_args(decl, ty)))
    }

    /// The enum with the canonical name.
    pub fn enum_decl(&self, name: &str) -> Option<&EnumDecl> {
        self.enums.get(name).map(|decl| &**decl)
    }

    /// The type of a value of a constructor: its enum, with the arguments of `ty` if it is a value of that enum.
    pub fn ctor_type(&self, name: &str, ty: Option<&Ty>) -> Option<Ty> {
        let (decl, _) = self.ctor(name)?;
        Some(Ty::Enum(decl.name.clone(), Rc::new(Types::enum_args(decl, ty))))
    }

    /// The type of a value of a constructor whose type was `ty`, now that a part of it has the type `now`, and whether
    /// it cannot be told that the part agrees with what is beside it. `beside` says whether the value has another part
    /// that is declared as the part at an index is. What the value left open is settled by the part, so that the other
    /// parts must agree with it from then on. The error is the type that the part should have had, if it uses a type
    /// parameter that was open more than once and disagrees with itself about it. It is `None` if there is no such
    /// constructor or part.
    pub fn with_part(
        &self,
        name: &str,
        index: usize,
        ty: &Ty,
        now: &Ty,
        beside: impl Fn(usize) -> bool,
    ) -> Result<Option<(Ty, bool)>, Ty> {
        let Some((decl, variant)) = self.ctor(name) else {
            return Ok(None);
        };
        let parts = part_types(variant);
        let Some(&declared) = parts.get(index) else {
            return Ok(None);
        };
        let mut arguments = TypeArguments::new(decl);
        for ((found, param), arg) in arguments
            .found
            .iter_mut()
            .zip(&decl.params)
            .zip(Types::enum_args(decl, Some(ty)))
        {
            // An argument that only this part uses is whatever the part now says.
            let elsewhere = (0..parts.len()).any(|at| beside(at) && mentions(parts[at], &param.name));
            if elsewhere || !mentions(declared, &param.name) {
                found.seen = arg.clone();
                found.ty = arg;
            }
        }
        arguments.add(declared, Some(now))?;
        let undecided = arguments.undecided();
        Ok(Some((arguments.finish(), undecided)))
    }

    /// The parameters of a tuple constructor, with their types, given the type of the value.
    pub fn tuple_params(&self, name: &str, ty: Option<&Ty>) -> Option<(Vec<crate::ast::Parameter>, Vec<Ty>)> {
        let (decl, variant) = self.ctor(name)?;
        let VariantBody::Tuple(params) = &variant.body else {
            return None;
        };
        let args = Types::enum_args(decl, ty);
        let tys = params.iter().map(|p| instantiate(&p.ty, &decl.params, &args)).collect();
        Some((params.clone(), tys))
    }

    /// The type of the elements of an array, bare or as the body of a constructor, given the type of the value.
    pub fn element_type(&self, value: &Value, ty: Option<&Ty>) -> Option<Ty> {
        match (&value.kind, ty) {
            (ValueKind::Array(_), Some(Ty::Array(element))) => Some((**element).clone()),
            (ValueKind::Tagged { name, .. }, _) => {
                let (decl, variant) = self.ctor(name)?;
                let VariantBody::Array(element) = &variant.body else {
                    return None;
                };
                Some(instantiate(element, &decl.params, &Types::enum_args(decl, ty)))
            }
            _ => None,
        }
    }

    /// The default value of a type, which is what an omitted argument or field is: the zero of a number, the empty
    /// string and the empty array, the record of the defaults of its fields, and the first constructor of an enum with
    /// the defaults of its fields. The check of the value has found that it can be worked out within the limit.
    pub fn default_value(&self, ty: &Ty, pos: Pos) -> Result<Value, String> {
        self.build_default(ty, pos).map_err(|why| match why {
            Unbuilt::TooLarge | Unbuilt::TooDeep => {
                "The default value of what is left out is too large to work out".to_string()
            }
            Unbuilt::None(message) => message,
        })
    }

    /// The default value of a type, as `default_value` gives it, for a caller that needs to know why there is none.
    pub fn build_default(&self, ty: &Ty, pos: Pos) -> Result<Value, Unbuilt> {
        let mut budget = self.default_limit;
        self.default_in(ty, pos, &mut budget, 0)
    }

    fn default_in(&self, ty: &Ty, pos: Pos, budget: &mut usize, depth: u32) -> Result<Value, Unbuilt> {
        // The check of the value counted the nodes against the same limit, so these are defensive checks that keep the
        // recursion bounded whatever the declarations are.
        // The outermost value is at depth 0, and is a level itself, as the parser counts them.
        if depth >= MAX_DEPTH {
            return Err(Unbuilt::TooDeep);
        }
        if *budget == 0 {
            return Err(Unbuilt::TooLarge);
        }
        *budget -= 1;
        let value = |kind| Ok(Value { pos, kind });
        match ty {
            Ty::Nat => value(ValueKind::Nat("0".to_string())),
            Ty::Int => value(ValueKind::Int("+0".to_string())),
            Ty::Float => value(ValueKind::Float("0.0".to_string())),
            Ty::Str => value(ValueKind::Str(String::new())),
            Ty::Temporal(TemporalType::TimeOfDay) => value(ValueKind::TimeOfDay {
                text: temporal::TimeOfDay::MIDNIGHT.to_string(),
                value: temporal::TimeOfDay::MIDNIGHT,
            }),
            Ty::Temporal(temporal) => Err(Unbuilt::None(format!("Type {} has no default value", temporal.name()))),
            Ty::Regex => Err(Unbuilt::None("Type Regex has no default value".to_string())),
            Ty::Array(_) => value(ValueKind::Array(Vec::new())),
            Ty::Record(fields) => {
                let mut members = Vec::new();
                for (name, field) in fields.iter() {
                    members.push(Member {
                        name: name.clone(),
                        pos,
                        value: self.default_in(field, pos, budget, depth + 1)?,
                    });
                }
                value(ValueKind::Record(members))
            }
            Ty::Enum(name, args) => {
                let Some(decl) = self.enums.get(name) else {
                    return Err(Unbuilt::None(format!("Cannot work out the default value of {}", name)));
                };
                let Some(variant) = decl.variants.first() else {
                    return Err(Unbuilt::None(format!("Cannot work out the default value of {}", name)));
                };
                let body = match &variant.body {
                    VariantBody::Unit => None,
                    VariantBody::Array(_) => Some(TaggedBody::Array(Vec::new())),
                    VariantBody::Record(fields) => {
                        let mut members = Vec::new();
                        for (field, field_ty) in instantiate_fields(fields, &decl.params, args) {
                            members.push(Member {
                                name: field,
                                pos,
                                value: self.default_in(&field_ty, pos, budget, depth + 1)?,
                            });
                        }
                        Some(TaggedBody::Record(members))
                    }
                    VariantBody::Tuple(params) => {
                        let mut out = Vec::new();
                        for p in params {
                            let p_ty = instantiate(&p.ty, &decl.params, args);
                            out.push(Argument {
                                name: p.name.clone(),
                                pos,
                                value: self.default_in(&p_ty, pos, budget, depth + 1)?,
                            });
                        }
                        Some(TaggedBody::Tuple(out))
                    }
                };
                value(ValueKind::Tagged {
                    name: variant.name.clone(),
                    body,
                })
            }
            // The declaration of an optional part that needs one of these is refused, so this is a defensive check.
            _ => Err(Unbuilt::None(format!("Type {} has no default value", type_name(ty)))),
        }
    }
}

/// The type of a const: its declared type, or the type that was inferred for it, with the open type for each type that
/// it leaves open.
fn const_type(constant: &ConstDecl, env: &dyn ConstScope) -> Option<Ty> {
    match &constant.ty {
        Some(ty) => {
            let args: Vec<Ty> = constant.params.iter().map(|_| open()).collect();
            Some(instantiate(ty, &constant.params, &args))
        }
        None => {
            let (ty, arity) = env.inferred(&constant.name)?;
            let args: Vec<Ty> = (0..arity).map(|_| open()).collect();
            Some(fill(ty, &args))
        }
    }
}

/// The length of the text of a type, in bytes, from which its parts are left out as `...`.
const LONG_TYPE: usize = 200;

/// A type as it is written, with the names of enums shown without their projects, for a message. A type can share its
/// parts, so that its text is far longer than the query that it comes from, and the parts of a long one are left out.
pub fn type_name(ty: &Ty) -> String {
    let mut out = String::new();
    write_type(ty, &mut out);
    out
}

fn write_type(ty: &Ty, out: &mut String) {
    if out.len() >= LONG_TYPE {
        out.push_str("...");
        return;
    }
    match ty {
        Ty::Nat => out.push_str("Nat"),
        Ty::Int => out.push_str("Int"),
        Ty::Float => out.push_str("Float"),
        Ty::Str => out.push_str("String"),
        Ty::Temporal(temporal) => out.push_str(temporal.name()),
        Ty::Regex => out.push_str("Regex"),
        Ty::Array(element) => {
            out.push('[');
            write_type(element, out);
            out.push(']');
        }
        Ty::Record(fields) if fields.is_empty() => out.push_str("{}"),
        Ty::Record(fields) => {
            out.push_str("{ ");
            for (index, (name, field)) in fields.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                if out.len() >= LONG_TYPE {
                    out.push_str("...");
                    break;
                }
                out.push_str(name);
                out.push_str(": ");
                write_type(field, out);
            }
            out.push_str(" }");
        }
        Ty::Enum(name, args) => {
            out.push_str(name.split('@').next().unwrap_or(name));
            if !args.is_empty() {
                out.push('<');
                for (index, arg) in args.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    write_type(arg, out);
                }
                out.push('>');
            }
        }
        // A written number is shown as the kind that it is written as.
        _ => match written(ty) {
            Some(kind) => write_type(&number_type(kind), out),
            None => out.push('_'),
        },
    }
}

/// Whether two types agree, comparing their arguments, elements and fields. A part that is not known agrees with
/// anything when `lenient`, and with nothing otherwise.
pub fn agree(a: &Ty, b: &Ty, lenient: bool) -> bool {
    agree_parts(a, b, lenient, &mut Compared::default())
}

fn agree_parts<'t>(a: &'t Ty, b: &'t Ty, lenient: bool, done: &mut Compared<'t>) -> bool {
    if !known(a) || !known(b) {
        return lenient;
    }
    match (a, b) {
        _ if done.already(a, b) => true,
        (Ty::Enum(x, xs), Ty::Enum(y, ys)) => {
            x == y && xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(p, q)| agree_parts(p, q, lenient, done))
        }
        (Ty::Array(x), Ty::Array(y)) => agree_parts(x, y, lenient, done),
        (Ty::Record(xs), Ty::Record(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys.iter())
                    .all(|((n, p), (m, q))| n == m && agree_parts(p, q, lenient, done))
        }
        (Ty::Temporal(x), Ty::Temporal(y)) => x == y,
        (x, y) => std::mem::discriminant(x) == std::mem::discriminant(y),
    }
}

/// The type that values of two types have when they are put in one array: the same type, with each number the wider
/// of the two, as the inference of the types joins `[1, 2.5]` into `[Float]`. A part that is not known in either stays
/// not known, since a type that is narrower than one of the values would misread it. The open type has no values to
/// misread, so it gives way to the other. Types that do not join have none.
pub fn join(a: &Ty, b: &Ty) -> Option<Ty> {
    if is_open(a) {
        return Some(b.clone());
    }
    if is_open(b) {
        return Some(a.clone());
    }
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
pub fn compatible(new: &Ty, at: &Ty) -> bool {
    compatible_parts(new, at, &mut Compared::default())
}

fn compatible_parts<'t>(new: &'t Ty, at: &'t Ty, done: &mut Compared<'t>) -> bool {
    match (new, at) {
        (Ty::Nat, Ty::Int | Ty::Float) | (Ty::Int, Ty::Float) => true,
        (x, y) if !known(x) || !known(y) => true,
        // Types that share their parts are the same, and to look into them could double the work at each level.
        (Ty::Array(x), Ty::Array(y)) if Rc::ptr_eq(x, y) => true,
        (Ty::Record(x), Ty::Record(y)) if Rc::ptr_eq(x, y) => true,
        (Ty::Enum(n, x), Ty::Enum(m, y)) if Rc::ptr_eq(x, y) => n == m,
        (x, y) if done.already(x, y) => true,
        // A number widens where it is inside another type too, as it does when the value is fitted as the query runs.
        (Ty::Array(x), Ty::Array(y)) => compatible_parts(x, y, done),
        // The fields are paired by name and not by position, as `fits` and the checker do, so the order that the
        // fields are declared in makes no difference. The lengths are equal and the names of a record differ, so
        // every field of one is a field of the other.
        (Ty::Record(xs), Ty::Record(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .all(|(n, p)| ys.iter().any(|(m, q)| n == m && compatible_parts(p, q, done)))
        }
        (Ty::Enum(x, xs), Ty::Enum(y, ys)) => {
            x == y && xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(p, q)| compatible_parts(p, q, done))
        }
        (x, y) => agree(x, y, true),
    }
}

/// What uniting two types makes of a part that is not known in one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotKnown {
    /// It is not known in the result either, so that the result is the type of every value.
    Stays,
    /// It is what the other type has there, so that everything that is known is compared.
    GivesWay,
}

/// The type that a type parameter has if values of two types are given for it, or `None` if they disagree. Numbers
/// widen wherever they are, as they do in the check of a value, which is what this is for: `join` is for the elements
/// of an array, which has rules of its own in a query. The kind of a written number stays free to adapt until it meets
/// a number that is not written, and an open type gives way to the other. `doubt` is set if a type that is not known
/// meets one that it may disagree with, even if both are the type of one value: a type that is not known is never taken
/// to agree.
fn unite(a: &Ty, b: &Ty, not_known: NotKnown, doubt: &mut bool) -> Option<Ty> {
    unite_parts(a, b, not_known, doubt, &mut HashMap::new())
}

/// Unites two types as `unite` does. `done` has the pairs of shared parts so far.
fn unite_parts<'t>(
    a: &'t Ty,
    b: &'t Ty,
    not_known: NotKnown,
    doubt: &mut bool,
    done: &mut HashMap<SharedPair<'t>, Ty>,
) -> Option<Ty> {
    if is_open(a) {
        return Some(b.clone());
    }
    if is_open(b) {
        return Some(a.clone());
    }
    // A number, with whether it is written.
    let number = |ty: &Ty| match ty {
        Ty::Nat => Some((NumKind::Nat, false)),
        Ty::Int => Some((NumKind::Int, false)),
        Ty::Float => Some((NumKind::Float, false)),
        _ => written(ty).map(|kind| (kind, true)),
    };
    *doubt |= (vague(a) || vague(b)) && !(marked(a) && marked(b));
    match (vague(a), vague(b), not_known) {
        (true, _, NotKnown::Stays) | (_, true, NotKnown::GivesWay) => return Some(a.clone()),
        (_, true, NotKnown::Stays) | (true, _, NotKnown::GivesWay) => return Some(b.clone()),
        (false, false, _) => {}
    }
    if let (Some((k, x)), Some((l, y))) = (number(a), number(b)) {
        let kind = if widens(k, l) { l } else { k };
        return Some(if x && y { written_type(kind) } else { number_type(kind) });
    }
    // Types that share their parts are the same, so all that is left to find is whether they are known.
    let same = match (a, b) {
        (Ty::Array(x), Ty::Array(y)) => Rc::ptr_eq(x, y),
        (Ty::Record(xs), Ty::Record(ys)) => Rc::ptr_eq(xs, ys),
        (Ty::Enum(n, xs), Ty::Enum(m, ys)) => n == m && Rc::ptr_eq(xs, ys),
        _ => false,
    };
    if same {
        *doubt = *doubt || doubtful(a, &mut HashSet::new());
        return Some(a.clone());
    }
    let shared = shared_pair(a, b);
    if let Some(united) = shared.and_then(|shared| done.get(&shared)) {
        return Some(united.clone());
    }
    let united = match (a, b) {
        (Ty::Str, Ty::Str) | (Ty::Regex, Ty::Regex) => Some(a.clone()),
        (Ty::Temporal(x), Ty::Temporal(y)) if x == y => Some(a.clone()),
        (Ty::Array(x), Ty::Array(y)) => Some(Ty::Array(Rc::new(unite_parts(x, y, not_known, doubt, done)?))),
        (Ty::Record(xs), Ty::Record(ys)) if xs.len() == ys.len() => {
            // The names of a record differ, so with equal lengths every field of one is a field of the other.
            let mut fields = Vec::new();
            for (n, x) in xs.iter() {
                let (_, y) = ys.iter().find(|(m, _)| m == n)?;
                fields.push((n.clone(), unite_parts(x, y, not_known, doubt, done)?));
            }
            Some(Ty::Record(Rc::new(fields)))
        }
        (Ty::Enum(n, xs), Ty::Enum(m, ys)) if n == m && xs.len() == ys.len() => {
            let args = xs
                .iter()
                .zip(ys.iter())
                .map(|(x, y)| unite_parts(x, y, not_known, doubt, done))
                .collect::<Option<Vec<_>>>()?;
            Some(Ty::Enum(n.clone(), Rc::new(args)))
        }
        _ => None,
    }?;
    if let Some(shared) = shared {
        done.insert(shared, united.clone());
    }
    Some(united)
}

/// Whether it cannot be told that a value of one type can go where another is expected, since something that is not
/// known in one of them meets something that it may disagree with.
pub fn in_doubt(new: &Ty, at: &Ty) -> bool {
    let mut doubt = false;
    unite(at, new, NotKnown::Stays, &mut doubt);
    doubt
}

/// Whether it cannot be told that a value of a type can be a part of a constructor that is declared with another. What
/// is not known in the declared type is a type parameter, which the parts of the constructor are compared for.
pub fn in_doubt_as_part(new: &Ty, declared: &Ty) -> bool {
    in_doubt(new, &with_unknown(declared, &open()))
}

/// Whether values of two types can be given for one type parameter, or be put in one array, as far as the types tell.
/// Numbers go together wherever they are.
pub fn unites(a: &Ty, b: &Ty) -> bool {
    // Whether there is doubt is not asked, so it is given as there already, which saves looking for it.
    unite(a, b, NotKnown::GivesWay, &mut true).is_some()
}

/// The one type of several values, such as the elements of an array, or the parts of a constructor that use one type
/// parameter.
pub struct Agreement {
    /// The type of all of the values, which is not known if that of any of them is not.
    ty: Ty,
    /// What is known of the values whose types are known, which the types of further values must agree with.
    seen: Ty,
    /// Whether two of the values could not be compared, since the type of one of them is not known where that of the
    /// other says something.
    undecided: bool,
}

/// A type disagrees with those before it.
#[derive(Debug)]
pub struct Disagree;

impl Default for Agreement {
    /// The type of no values, which any value agrees with.
    fn default() -> Agreement {
        Agreement {
            ty: open(),
            seen: open(),
            undecided: false,
        }
    }
}

impl Agreement {
    /// Takes in one more value, by its type.
    pub fn add(&mut self, found: &Ty) -> Result<(), Disagree> {
        // Any doubt is found below, so it is given as there already, which saves looking for it twice.
        self.seen = unite(&self.seen, found, NotKnown::GivesWay, &mut true).ok_or(Disagree)?;
        self.ty = unite(&self.ty, found, NotKnown::Stays, &mut self.undecided).ok_or(Disagree)?;
        Ok(())
    }

    /// What is known so far of the type.
    pub fn seen(&self) -> &Ty {
        &self.seen
    }

    /// Whether the values could not all be compared, since the type of one is not known where that of another says
    /// something. A `None` says nothing of its `T`, so it can always be compared.
    pub fn undecided(&self) -> bool {
        self.undecided
    }

    /// The type of all of the values.
    pub fn finish(self) -> Ty {
        self.ty
    }
}

/// The type arguments of a value of an enum, which are worked out from the parts that its constructor is given.
pub struct TypeArguments<'d> {
    decl: &'d EnumDecl,
    found: Vec<Agreement>,
}

impl<'d> TypeArguments<'d> {
    /// The arguments of a value of the enum, with nothing known of them yet.
    pub fn new(decl: &'d EnumDecl) -> TypeArguments<'d> {
        TypeArguments {
            decl,
            found: decl.params.iter().map(|_| Agreement::default()).collect(),
        }
    }

    /// Takes in a part of the constructor, from the type that it is declared with and the type that it was found to
    /// have, if that is known. If it disagrees with an earlier part about a type parameter, the error is the type that
    /// it should have had. Only the type parameters are looked at: whether the rest of the type fits is for the caller
    /// to check.
    pub fn add(&mut self, declared: &Type, found: Option<&Ty>) -> Result<(), Ty> {
        // A constructor of an enum without parameters has nothing to work out, which is the usual case.
        if self.decl.params.is_empty() {
            return Ok(());
        }
        self.take(declared, found.unwrap_or(&unknown())).map_err(|Disagree| {
            let args: Vec<Ty> = self.found.iter().map(|f| f.seen.clone()).collect();
            instantiate(declared, &self.decl.params, &args)
        })
    }

    fn take(&mut self, declared: &Type, found: &Ty) -> Result<(), Disagree> {
        match declared {
            Type::Ref { name, args, .. } => {
                if let Some(index) = self.decl.params.iter().position(|p| p.name == *name) {
                    return self.found[index].add(found);
                }
                match found {
                    Ty::Enum(of, found) if of == name && found.len() == args.len() => args
                        .iter()
                        .zip(found.iter())
                        .try_for_each(|(declared, found)| self.take(declared, found)),
                    _ => args.iter().try_for_each(|arg| self.take(arg, &within(found))),
                }
            }
            Type::Array(element) => match found {
                Ty::Array(found) => self.take(element, found),
                _ => self.take(element, &within(found)),
            },
            Type::Record(fields) => fields.iter().try_for_each(|field| {
                let found = match found {
                    Ty::Record(found) => found
                        .iter()
                        .find(|(name, _)| *name == field.name)
                        .map_or_else(unknown, |(_, ty)| ty.clone()),
                    _ => within(found),
                };
                self.take(&field.ty, &found)
            }),
        }
    }

    /// Whether the uses of some type parameter could not all be compared.
    pub fn undecided(&self) -> bool {
        self.found.iter().any(Agreement::undecided)
    }

    /// The type of the value.
    pub fn finish(self) -> Ty {
        let args = self.found.into_iter().map(|f| f.ty).collect();
        Ty::Enum(self.decl.name.clone(), Rc::new(args))
    }
}

/// The type of what is inside a value whose own type does not tell it.
fn within(ty: &Ty) -> Ty {
    if is_open(ty) {
        open()
    } else {
        unknown()
    }
}

/// The types that the parts of a constructor are declared with, in order.
fn part_types(variant: &Variant) -> Vec<&Type> {
    match &variant.body {
        VariantBody::Unit => Vec::new(),
        VariantBody::Record(fields) => fields.iter().map(|f| &f.ty).collect(),
        VariantBody::Tuple(params) => params.iter().map(|p| &p.ty).collect(),
        VariantBody::Array(element) => vec![element],
    }
}

/// Whether a declared type uses a type parameter.
fn mentions(ty: &Type, param: &str) -> bool {
    match ty {
        Type::Ref { name, args, .. } => name == param || args.iter().any(|arg| mentions(arg, param)),
        Type::Array(element) => mentions(element, param),
        Type::Record(fields) => fields.iter().any(|f| mentions(&f.ty, param)),
    }
}

/// The type of a place once a new value that fits it has been put there: what was open or not known is now as the value
/// has it, and the rest is as it was.
pub fn settled(at: &Ty, new: &Ty) -> Ty {
    settled_parts(at, new, &mut HashMap::new())
}

/// Settles a type as `settled` does. `done` has the pairs of shared parts so far.
fn settled_parts<'t>(at: &'t Ty, new: &'t Ty, done: &mut HashMap<SharedPair<'t>, Ty>) -> Ty {
    let shared = shared_pair(at, new);
    if let Some(made) = shared.and_then(|shared| done.get(&shared)) {
        return made.clone();
    }
    let made = match (at, new) {
        _ if is_open(at) || vague(at) => new.clone(),
        // The new value brings what is not known with it.
        _ if vague(new) => unmarked(at),
        (Ty::Array(x), Ty::Array(y)) => Ty::Array(Rc::new(settled_parts(x, y, done))),
        (Ty::Record(xs), Ty::Record(ys)) => {
            let field = |(name, x): &'t (String, Ty)| {
                let new = ys.iter().find(|(other, _)| other == name);
                let ty = new.map_or_else(|| x.clone(), |(_, y)| settled_parts(x, y, done));
                (name.clone(), ty)
            };
            Ty::Record(Rc::new(xs.iter().map(field).collect()))
        }
        (Ty::Enum(n, xs), Ty::Enum(m, ys)) if n == m && xs.len() == ys.len() => {
            let args = xs
                .iter()
                .zip(ys.iter())
                .map(|(x, y)| settled_parts(x, y, done))
                .collect();
            Ty::Enum(n.clone(), Rc::new(args))
        }
        _ => at.clone(),
    };
    if let Some(shared) = shared {
        done.insert(shared, made.clone());
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Declares stand-ins for the types that a types file cannot name.
    const STAND_INS: &str = "enum StandIns<Open, Unknown, WNat, WInt, WFloat> = StandIns;";

    fn enums(text: &str) -> Vec<EnumDecl> {
        crate::parser::parse(text).expect("the declarations parse").enums
    }

    /// Reads a type, in which the parameters of `StandIns` are the types that they are named after.
    fn ty(text: &str) -> Ty {
        let stand_ins = enums(STAND_INS).remove(0);
        let args = [
            open(),
            unknown(),
            written_type(NumKind::Nat),
            written_type(NumKind::Int),
            written_type(NumKind::Float),
        ];
        let decl = enums(&format!("enum D = D({});", text)).remove(0);
        let VariantBody::Tuple(params) = &decl.variants[0].body else {
            panic!("expected a tuple");
        };
        instantiate(&params[0].ty, &stand_ins.params, &args)
    }

    /// The parts of the declared constructor, taken in with the types given for them, in the order given.
    fn argue(decl: &str, found: &[(usize, &str)]) -> Result<(String, bool), String> {
        let decl = enums(decl).remove(0);
        let VariantBody::Tuple(params) = &decl.variants[0].body else {
            panic!("expected a tuple");
        };
        let mut arguments = TypeArguments::new(&decl);
        for (index, found) in found {
            arguments
                .add(&params[*index].ty, Some(&ty(found)))
                .map_err(|wanted| type_name(&wanted))?;
        }
        let undecided = arguments.undecided();
        Ok((format!("{:?}", arguments.finish()), undecided))
    }

    fn pair(a: &str, b: &str) -> Result<(String, bool), String> {
        argue("enum Pair<T> = Pair(T, T);", &[(0, a), (1, b)])
    }

    #[test]
    fn the_parts_say_together_what_a_type_parameter_is() {
        for (a, b, expected) in [
            ("Nat", "Nat", "Nat"),
            // Numbers join, wherever they are, and a written one adapts until it meets one that is not written.
            ("Nat", "Float", "Float"),
            ("Nat", "WFloat", "Float"),
            ("WNat", "Float", "Float"),
            ("WNat", "Nat", "Nat"),
            ("WNat", "WInt", "WInt"),
            ("Box<Nat>", "Box<Float>", "Box<Float>"),
            ("[Nat]", "[Int]", "[Int]"),
            ("Two<Nat, Float>", "Two<Float, Nat>", "Two<Float, Float>"),
            // An open type gives way, whichever part it is in.
            ("Open", "String", "String"),
            ("Box<Open>", "Box<Nat>", "Box<Nat>"),
            ("[Open]", "[String]", "[String]"),
            ("Two<Open, Nat>", "Two<String, Open>", "Two<String, Nat>"),
            ("Box<Open>", "Box<Open>", "Box<Open>"),
            // A type that is not known does not, not even to an open one.
            ("Unknown", "Nat", "Unknown"),
            ("Unknown", "WNat", "Unknown"),
            ("Unknown", "Open", "Unknown"),
            ("Box<Unknown>", "Box<Nat>", "Box<Unknown>"),
            (
                "{ a: Nat, b: Unknown }",
                "{ a: Float, b: String }",
                "{ a: Float, b: Unknown }",
            ),
        ] {
            let expected = Ty::Enum("Pair".to_string(), Rc::new(vec![ty(expected)]));
            // An open type says nothing that the type that is not known could disagree with.
            let undecided = format!("{:?}", expected).contains('?') && a != "Open" && b != "Open";
            let expected = Ok((format!("{:?}", expected), undecided));
            assert_eq!(pair(a, b), expected, "{} with {}", a, b);
            assert_eq!(pair(b, a), expected, "{} with {}", b, a);
        }
    }

    #[test]
    fn a_part_that_disagrees_is_told_the_type_that_it_should_have_had() {
        for (a, b) in [
            ("Nat", "String"),
            ("Box<Nat>", "Box<String>"),
            ("Box<Nat>", "[Nat]"),
            ("Date", "DateTime"),
            ("{ a: Nat }", "{ a: String }"),
            ("{ a: Nat }", "{ b: Nat }"),
            ("{ a: Nat }", "{ a: Nat, b: Nat }"),
        ] {
            assert_eq!(pair(a, b), Err(a.to_string()));
            assert_eq!(pair(b, a), Err(b.to_string()));
        }
        // A written number is shown as the kind that it is written as.
        assert_eq!(pair("Box<WNat>", "Box<String>"), Err("Box<Nat>".to_string()));
    }

    #[test]
    fn the_fields_of_records_are_paired_by_name() {
        assert!(pair("{ a: Nat, b: String }", "{ b: String, a: Nat }").is_ok());
        assert!(pair("{ a: Nat, b: String }", "{ a: String, b: Nat }").is_err());
    }

    #[test]
    fn a_type_that_is_not_known_does_not_hide_what_the_others_say() {
        let tri = |parts: &[(usize, &str)]| argue("enum Tri<T> = Tri(T, T, T);", parts);
        for at in 0..3 {
            let mut parts = vec![(0, "Nat"), (1, "String")];
            parts.insert(at, (2, "Unknown"));
            assert!(tri(&parts).is_err());
            let mut parts = vec![(0, "Box<Nat>"), (1, "Box<String>")];
            parts.insert(at, (2, "Box<Unknown>"));
            assert!(tri(&parts).is_err());
        }
    }

    #[test]
    fn a_parameter_is_found_inside_the_declared_type_of_a_part() {
        let list = |parts: &[(usize, &str)]| argue("enum List<T> = Cons(T, List<T>);", parts);
        assert_eq!(
            list(&[(0, "String"), (1, "List<Nat>")]),
            Err("List<String>".to_string())
        );
        assert_eq!(list(&[(1, "List<Nat>"), (0, "String")]), Err("Nat".to_string()));
        assert!(list(&[(0, "String"), (1, "List<Open>")]).is_ok_and(|(_, undecided)| !undecided));
        // Nothing is known of a list whose own type is not known, but that of an open one is open.
        assert!(list(&[(0, "String"), (1, "Unknown")]).is_ok_and(|(_, undecided)| undecided));
        assert!(list(&[(0, "String"), (1, "Open")]).is_ok_and(|(_, undecided)| !undecided));

        // One part can disagree with itself.
        let e = "enum E<T> = E({ a: T, b: [T] });";
        assert!(argue(e, &[(0, "{ a: Nat, b: [Float] }")]).is_ok());
        assert_eq!(
            argue(e, &[(0, "{ a: Nat, b: [String] }")]),
            Err("{ a: Nat, b: [Nat] }".to_string())
        );
    }

    #[test]
    fn a_type_that_is_not_known_leaves_nothing_undecided_if_no_other_part_uses_it() {
        let two = |parts: &[(usize, &str)]| argue("enum Two<A, B> = Two(A, B, Nat);", parts);
        assert!(two(&[(0, "Unknown"), (1, "Nat"), (2, "Unknown")]).is_ok_and(|(_, undecided)| !undecided));
    }

    #[test]
    fn a_type_that_is_not_known_is_in_doubt_only_where_another_says_something() {
        for (a, b, undecided) in [
            ("Box<Unknown>", "Box<Open>", false),
            ("Two<Unknown, Nat>", "Two<Open, Nat>", false),
            ("Two<Unknown, Open>", "Two<Open, Unknown>", false),
            ("Two<Unknown, Open>", "Two<Nat, Unknown>", true),
            ("[Unknown]", "[Unknown]", true),
        ] {
            assert!(
                pair(a, b).is_ok_and(|(_, found)| found == undecided),
                "{} with {}",
                a,
                b
            );
            assert!(
                pair(b, a).is_ok_and(|(_, found)| found == undecided),
                "{} with {}",
                b,
                a
            );
        }
        // One part can use a parameter more than once.
        let e = "enum E<T> = E({ a: T, b: T });";
        for (part, undecided) in [
            ("{ a: Unknown, b: Unknown }", true),
            ("{ a: Unknown, b: Nat }", true),
            ("{ a: Unknown, b: Open }", false),
        ] {
            assert!(
                argue(e, &[(0, part)]).is_ok_and(|(_, found)| found == undecided),
                "{}",
                part
            );
        }
    }

    #[test]
    fn a_type_that_shares_its_parts_is_united_with_itself_at_once() {
        let mut ty = Ty::Str;
        for _ in 0..200 {
            ty = Ty::Record(Rc::new(vec![("a".to_string(), ty.clone()), ("b".to_string(), ty)]));
        }
        assert!(unite(&ty, &ty, NotKnown::Stays, &mut false).is_some());
        assert!(unite(&ty, &ty, NotKnown::GivesWay, &mut false).is_some());
    }

    #[test]
    fn a_type_that_is_not_known_is_in_doubt_even_beside_itself() {
        for (text, expected) in [("Box<Unknown>", true), ("Box<Nat>", false), ("Box<Open>", false)] {
            let ty = ty(text);
            for (a, b) in [(&ty, &ty), (&ty, &ty.clone())] {
                let mut doubt = false;
                assert!(unite(a, b, NotKnown::Stays, &mut doubt).is_some());
                assert_eq!(doubt, expected, "{}", text);
            }
            // What an `update` did not touch was together before.
            let before = untouched(&ty);
            let mut doubt = false;
            assert!(unite(&before, &before, NotKnown::Stays, &mut doubt).is_some());
            assert!(!doubt, "{}", text);
        }
    }

    #[test]
    fn a_walk_of_a_type_takes_each_shared_part_once() {
        let nested = |innermost: Ty| {
            (0..200).fold(innermost, |ty, _| {
                Ty::Record(Rc::new(vec![("a".to_string(), ty.clone()), ("b".to_string(), ty)]))
            })
        };
        // The two types are the same, but do not share their parts with each other.
        for (a, b, expected) in [
            (Ty::Str, Ty::Str, false),
            (unknown(), unknown(), true),
            (open(), Ty::Nat, false),
        ] {
            let (a, b) = (nested(a), nested(b));
            let mut doubt = false;
            assert!(unite(&a, &b, NotKnown::Stays, &mut doubt).is_some());
            assert_eq!(doubt, expected);
            let made = settled(&untouched(&a), &b);
            assert!(unite(&unmarked(&made), &b, NotKnown::GivesWay, &mut false).is_some());
        }
    }

    #[test]
    fn the_text_of_a_long_type_leaves_out_its_parts() {
        let mut ty = Ty::Str;
        for _ in 0..200 {
            ty = Ty::Enum("Two".to_string(), Rc::new(vec![ty.clone(), ty]));
        }
        assert!(type_name(&ty).len() < 2000);
    }

    #[test]
    fn an_open_type_gives_way_when_types_are_joined() {
        for (a, b) in [("Box<Open>", "Box<Nat>"), ("Box<Nat>", "Box<Open>")] {
            let joined = join(&ty(a), &ty(b)).map(|ty| type_name(&ty));
            assert_eq!(joined.as_deref(), Some("Box<Nat>"));
        }
        let joined = join(&ty("Box<Unknown>"), &ty("Box<Nat>")).map(|ty| type_name(&ty));
        assert_eq!(joined.as_deref(), Some("Box<_>"));
    }
}
