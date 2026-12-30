//! What a typed query knows of the types: the declarations, owned so that they outlive the check that read them, and
//! the type of each value as far as it can be worked out from them. A typed query uses them to find a named argument
//! that was given by position, the default of one that was left out, the value of a const, and the kind of a number
//! that the types widen, as `5` in a `Float` field is a `Float`.

use crate::ast::{Argument, ConstDecl, EnumDecl, Member, TaggedBody, Value, ValueKind, Variant, VariantBody};
use crate::diagnostics::Pos;
use crate::limits::MAX_DEPTH;
use crate::parser::Parsed;
use crate::temporal;
use crate::typing::{fill, instantiate, instantiate_fields, TemporalType, Ty};
use std::collections::HashMap;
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

/// A type that is not known, such as an argument of an enum that is not known from the value alone.
pub fn unknown() -> Ty {
    Ty::Param("?".to_string())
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

    /// The constructor with the canonical name, with the enum that declares it.
    pub fn ctor(&self, name: &str) -> Option<(&EnumDecl, &Variant)> {
        self.ctors
            .get(name)
            .map(|(decl, index)| (&**decl, &decl.variants[*index]))
    }

    /// The value of a const and its type, if the name is a const.
    pub fn constant(&self, name: &str) -> Option<&(Value, Option<Ty>)> {
        self.consts.get(name)
    }

    /// The type of a top-level value, as far as the value tells: the enum of its constructor, with its arguments not
    /// known.
    pub fn type_of(&self, value: &Value) -> Option<Ty> {
        match &value.kind {
            ValueKind::Tagged { name, .. } => {
                let (decl, _) = self.ctor(name)?;
                let args = decl.params.iter().map(|_| unknown()).collect();
                Some(Ty::Enum(decl.name.clone(), Rc::new(args)))
            }
            _ => None,
        }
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

/// The type of a const: its declared type, or the type that was inferred for it, with the types that it leaves open
/// not known.
fn const_type(constant: &ConstDecl, env: &dyn ConstScope) -> Option<Ty> {
    match &constant.ty {
        Some(ty) => {
            let args: Vec<Ty> = constant.params.iter().map(|_| unknown()).collect();
            Some(instantiate(ty, &constant.params, &args))
        }
        None => {
            let (ty, arity) = env.inferred(&constant.name)?;
            let args: Vec<Ty> = (0..arity).map(|_| unknown()).collect();
            Some(fill(ty, &args))
        }
    }
}

/// A type as it is written, with the names of enums shown without their projects, for a message.
pub fn type_name(ty: &Ty) -> String {
    match ty {
        Ty::Nat => "Nat".to_string(),
        Ty::Int => "Int".to_string(),
        Ty::Float => "Float".to_string(),
        Ty::Str => "String".to_string(),
        Ty::Temporal(temporal) => temporal.name().to_string(),
        Ty::Regex => "Regex".to_string(),
        Ty::Array(element) => format!("[{}]", type_name(element)),
        Ty::Record(fields) if fields.is_empty() => "{}".to_string(),
        Ty::Record(fields) => {
            let fields: Vec<String> = fields.iter().map(|(n, t)| format!("{}: {}", n, type_name(t))).collect();
            format!("{{ {} }}", fields.join(", "))
        }
        Ty::Enum(name, args) => {
            let name = name.split('@').next().unwrap_or(name);
            if args.is_empty() {
                name.to_string()
            } else {
                let args: Vec<String> = args.iter().map(type_name).collect();
                format!("{}<{}>", name, args.join(", "))
            }
        }
        _ => "_".to_string(),
    }
}

/// Whether two types agree, comparing their arguments, elements and fields. A part that is not known agrees with
/// anything when `lenient`, and with nothing otherwise.
pub fn agree(a: &Ty, b: &Ty, lenient: bool) -> bool {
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
pub fn join(a: &Ty, b: &Ty) -> Option<Ty> {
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
