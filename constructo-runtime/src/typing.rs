//! The types of values as the checker and the evaluator of queries know them, and what the two share of working them
//! out. It is for `constructo` and the runtime itself, and not a part of the API that generated code relies on.

use crate::ast::{Argument, Field, Parameter, Type, TypeParam, ValueKind};
use crate::diagnostics::Pos;
use std::fmt;
use std::rc::Rc;

/// A failed type-check: where the offending term is, and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeError {
    pub pos: Pos,
    pub message: String,
}

pub type Result<T> = std::result::Result<T, TypeError>;

pub fn error<T>(pos: Pos, message: impl Into<String>) -> Result<T> {
    Err(TypeError {
        pos,
        message: message.into(),
    })
}

/// A type. The compound types share their parts, so that cloning a type, and so substituting it for a type parameter,
/// costs the same however large it is. Without that, a declaration such as `enum E<T> = Step(E<{ a: T, b: T }>)`
/// would double the size of the argument at each level of nesting in a value.
#[derive(Debug, Clone)]
pub enum Ty {
    Nat,
    Int,
    Float,
    Str,
    /// One of the date and time types.
    Temporal(TemporalType),
    Regex,
    Array(Rc<Ty>),
    Enum(String, Rc<Vec<Ty>>),
    Record(Rc<Vec<(String, Ty)>>),
    Var(usize),
    /// A type parameter of the const being checked, which stands for some unknown type.
    Param(String),
    /// A type that the value of a const left open, in the inferred type of it.
    Gen(usize),
}

/// The four date and time types, which are built in as `Nat` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TemporalType {
    Date,
    TimeOfDay,
    DateTime,
    OffsetDateTime,
}

impl TemporalType {
    /// The name of the type.
    pub fn name(self) -> &'static str {
        match self {
            TemporalType::Date => "Date",
            TemporalType::TimeOfDay => "TimeOfDay",
            TemporalType::DateTime => "DateTime",
            TemporalType::OffsetDateTime => "OffsetDateTime",
        }
    }

    /// The type of a value, if it is a date or time literal.
    pub fn of(kind: &ValueKind) -> Option<TemporalType> {
        match kind {
            ValueKind::Date { .. } => Some(TemporalType::Date),
            ValueKind::TimeOfDay { .. } => Some(TemporalType::TimeOfDay),
            ValueKind::DateTime { .. } => Some(TemporalType::DateTime),
            ValueKind::OffsetDateTime { .. } => Some(TemporalType::OffsetDateTime),
            _ => None,
        }
    }
}

/// Replaces the open types of an inferred type with the given types.
pub fn fill(ty: &Ty, args: &[Ty]) -> Ty {
    match ty {
        Ty::Gen(index) => args[*index].clone(),
        Ty::Array(element) => Ty::Array(Rc::new(fill(element, args))),
        Ty::Enum(name, enum_args) => Ty::Enum(name.clone(), Rc::new(enum_args.iter().map(|t| fill(t, args)).collect())),
        Ty::Record(fields) => Ty::Record(Rc::new(
            fields
                .iter()
                .map(|(name, field)| (name.clone(), fill(field, args)))
                .collect(),
        )),
        other => other.clone(),
    }
}

/// Matches the arguments of a tuple constructor to its parameters, returning the index of the parameter that each
/// argument is for, and the indexes of the optional parameters that no argument is for. A parameter can be bound at
/// most once, and must be bound unless it is optional.
pub fn bind_arguments(
    pos: Pos,
    constructor: &str,
    parameters: &[Parameter],
    arguments: &[Argument],
) -> Result<(Vec<usize>, Vec<usize>)> {
    let mut bound: Vec<Option<usize>> = vec![None; parameters.len()];
    let mut targets = Vec::with_capacity(arguments.len());
    for (index, argument) in arguments.iter().enumerate() {
        let target = match &argument.name {
            None if index < parameters.len() => index,
            None => {
                let message = format!(
                    "Constructor {} takes {} value(s) but has {}",
                    constructor,
                    parameters.len(),
                    arguments.len()
                );
                return error(argument.pos, message);
            }
            Some(name) => match parameters.iter().position(|p| p.name.as_deref() == Some(name)) {
                Some(target) => target,
                None => return error(argument.pos, format!("Unknown argument {} in {}", name, constructor)),
            },
        };
        if bound[target].is_some() {
            let name = parameters[target].name.as_deref();
            let message = match name {
                Some(name) => format!("Argument {} is given more than once in {}", name, constructor),
                None => format!("Argument {} is given more than once in {}", target + 1, constructor),
            };
            return error(argument.pos, message);
        }
        bound[target] = Some(index);
        targets.push(target);
    }
    // An unnamed parameter can only be bound by position, so leaving one out is a count error. It is reported before a
    // named parameter that is missing, as the count covers both.
    let unbound: Vec<usize> = (0..parameters.len()).filter(|&i| bound[i].is_none()).collect();
    if unbound.iter().any(|&i| parameters[i].name.is_none()) {
        let message = format!(
            "Constructor {} takes {} value(s) but has {}",
            constructor,
            parameters.len(),
            arguments.len()
        );
        return error(pos, message);
    }
    // Only an optional parameter takes the default value of its type.
    if let Some(parameter) = unbound.iter().map(|&i| &parameters[i]).find(|p| !p.optional) {
        let name = parameter.name.as_deref().unwrap_or_default();
        return error(pos, format!("Missing argument {} in {}", name, constructor));
    }
    Ok((targets, unbound))
}

pub fn instantiate_fields(fields: &[Field], params: &[TypeParam], args: &[Ty]) -> Vec<(String, Ty)> {
    fields
        .iter()
        .map(|f| (f.name.clone(), instantiate(&f.ty, params, args)))
        .collect()
}

/// Turns a declared type into a `Ty`, replacing the type parameters with the given arguments.
pub fn instantiate(ty: &Type, params: &[TypeParam], args: &[Ty]) -> Ty {
    match ty {
        Type::Ref {
            name, args: type_args, ..
        } => {
            if let Some(index) = params.iter().position(|p| p.name == *name) {
                return args[index].clone();
            }
            match name.as_str() {
                "Nat" => Ty::Nat,
                "Int" => Ty::Int,
                "Float" => Ty::Float,
                "String" => Ty::Str,
                "Date" => Ty::Temporal(TemporalType::Date),
                "TimeOfDay" => Ty::Temporal(TemporalType::TimeOfDay),
                "DateTime" => Ty::Temporal(TemporalType::DateTime),
                "OffsetDateTime" => Ty::Temporal(TemporalType::OffsetDateTime),
                "Regex" => Ty::Regex,
                _ => Ty::Enum(
                    name.clone(),
                    Rc::new(type_args.iter().map(|t| instantiate(t, params, args)).collect()),
                ),
            }
        }
        Type::Array(elem) => Ty::Array(Rc::new(instantiate(elem, params, args))),
        Type::Record(fields) => Ty::Record(Rc::new(instantiate_fields(fields, params, args))),
    }
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.pos)
    }
}
