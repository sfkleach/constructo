//! Validates a value against the `where` clauses of a schema, with the evaluator that `constructo check` uses, so that
//! the two make the same judgement with the same messages. The code that `constructo codegen` generates describes its
//! types as a [`Schema`] and asks a [`Validator`] of it about the values that it reads and that a program builds.
//!
//! The values that are validated must already fit their types, as a reader and a writer make sure of. The consts of
//! the schema are not validated again, since `codegen` has done that.

use crate::ast::{
    ConstDecl, EnumDecl, Field, Parameter, Type as AstType, TypeParam, TypesFile, Value, Variant, VariantBody,
    WhereClause,
};
use crate::codec::{self, Step};
use crate::diagnostics::Pos;
use crate::parser::{parse_values, Parsed};
use crate::query::eval::where_check::Validator as Clauses;
use crate::query::show_names;
use crate::query::types::ConstScope;
use crate::typing::{instantiate, Ty};
use std::collections::HashMap;
use std::fmt;

/// The types that values are validated against.
///
/// Each enum, constructor and const has a `name` that is its own in the whole schema, which the types and the clauses
/// of the schema refer to it by. A name of a project is written `Local@project`.
#[derive(Debug, Clone, Copy)]
pub struct Schema<'a> {
    /// The enums, those of the prelude that the values use included.
    pub enums: &'a [Enum<'a>],
    /// The consts.
    pub consts: &'a [Const<'a>],
    /// The most nodes that the default of an omitted argument may have.
    pub default_limit: usize,
}

/// An enum.
#[derive(Debug, Clone, Copy)]
pub struct Enum<'a> {
    /// The name by which the schema refers to it.
    pub name: &'a str,
    /// The name as a message shows it.
    pub written: &'a str,
    /// The type parameters.
    pub params: &'a [&'a str],
    /// The types file that declares it.
    pub file: &'a str,
    /// The constructors, in the order of the declaration.
    pub constructors: &'a [Constructor<'a>],
}

/// A constructor of an enum.
#[derive(Debug, Clone, Copy)]
pub struct Constructor<'a> {
    /// The name by which the schema refers to it.
    pub name: &'a str,
    /// The name as a message shows it.
    pub written: &'a str,
    /// The names that a value may have for it.
    pub read: &'a [&'a str],
    /// What it takes.
    pub body: Body<'a>,
    /// Its `where`, if it has one.
    pub condition: Option<Condition<'a>>,
}

/// What a constructor takes.
#[derive(Debug, Clone, Copy)]
pub enum Body<'a> {
    /// Nothing.
    Unit,
    /// A record, of the names and types of its fields.
    Record(&'a [(&'a str, Type<'a>)]),
    /// A tuple, of the names, where they have them, and types of its parameters.
    Tuple(&'a [(Option<&'a str>, Type<'a>)]),
    /// An array of one type.
    Array(Type<'a>),
}

/// A type.
#[derive(Debug, Clone, Copy)]
pub enum Type<'a> {
    /// A basic type, a type parameter, or an enum by its name in the schema, with its arguments.
    Named(&'a str, &'a [Type<'a>]),
    /// An array of one type.
    Array(&'a Type<'a>),
    /// A record type without a name.
    Record(&'a [(&'a str, Type<'a>)]),
}

/// A const.
#[derive(Debug, Clone, Copy)]
pub struct Const<'a> {
    /// The name by which the schema refers to it.
    pub name: &'a str,
    /// The names that a value may have for it.
    pub read: &'a [&'a str],
    /// The type parameters.
    pub params: &'a [&'a str],
    /// Its type.
    pub ty: Type<'a>,
    /// The text of its value, in which every constructor and const has a name that its `read` holds.
    pub value: &'a str,
}

/// The `where` of a constructor.
#[derive(Debug, Clone, Copy)]
pub struct Condition<'a> {
    /// The text of the expression, as the types file has it.
    pub text: &'a str,
    /// The line of its first character in the types file.
    pub line: u32,
    /// The column of its first character.
    pub col: u32,
    /// The names in the schema of the constructors and consts that the expression names, in the order in which they are
    /// written.
    pub names: &'a [&'a str],
}

/// Why a value is not valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    message: String,
    note: Option<String>,
    pos: Pos,
    condition: Option<(String, Pos)>,
    /// The steps from the innermost out.
    steps: Vec<Step>,
}

impl Violation {
    /// What is wrong, as `constructo check` says it.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// What `check` adds after the position: where the `where` is, and whether a default failed it.
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// The position of the value that failed, which means something only for a value that was read from text.
    pub fn pos(&self) -> Pos {
        self.pos
    }

    /// The types file and the position of the part of the `where` that failed.
    pub fn condition(&self) -> Option<(&str, Pos)> {
        self.condition.as_ref().map(|(file, pos)| (file.as_str(), *pos))
    }

    /// The steps from the value that was validated to the one that failed, from the innermost out.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The path to the value that failed, as in `shapes[0].colour`, which is empty for the value that was validated.
    pub fn path(&self) -> String {
        let error = self
            .steps
            .iter()
            .cloned()
            .fold(codec::Error::new(""), codec::Error::step);
        error.path()
    }
}

/// Shown as `shapes[0]: MESSAGE; NOTE`, with the path and the note only if there are any.
impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path();
        if !path.is_empty() {
            write!(f, "{}: ", path)?;
        }
        f.write_str(&self.message)?;
        if let Some(note) = &self.note {
            write!(f, "; {}", note)?;
        }
        Ok(())
    }
}

impl std::error::Error for Violation {}

/// A value that cannot be written, such as one that is nested too deeply, cannot be validated either, and is not
/// valid. The violation has the message and the path of the error, and no `where`.
impl From<codec::Error> for Violation {
    fn from(error: codec::Error) -> Violation {
        Violation {
            message: error.message().to_string(),
            note: None,
            pos: error.pos().unwrap_or(NOWHERE),
            condition: None,
            steps: error.steps().to_vec(),
        }
    }
}

/// Validates the values of the types of a schema.
pub struct Validator {
    /// `None` if the schema has no `where`, and then every value is valid.
    clauses: Option<Clauses>,
    /// The name in the schema of each constructor and const, by each name that a value may have for it.
    names: HashMap<String, String>,
    /// The names in the schema of projects, with how a message shows each, the longest first.
    written: Vec<(String, String)>,
}

impl Validator {
    /// Prepares a schema. It is an error if a part of it cannot be read, which a generated schema never is.
    pub fn new(schema: &Schema) -> Result<Validator, String> {
        let mut names = HashMap::new();
        let mut written = Vec::new();
        for decl in schema.enums {
            written.push((decl.name.to_string(), decl.written.to_string()));
            for constructor in decl.constructors {
                written.push((constructor.name.to_string(), constructor.written.to_string()));
                for read in constructor.read {
                    names.insert(read.to_string(), constructor.name.to_string());
                }
            }
        }
        for constant in schema.consts {
            for read in constant.read {
                names.insert(read.to_string(), constant.name.to_string());
            }
        }
        written.retain(|(name, shown)| name.contains('@') && name != shown);
        written.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));

        // One file is made for each enum, since each has a file of its own to name in a message.
        let mut files = Vec::new();
        let mut parsed = Vec::new();
        for decl in schema.enums {
            files.push(decl.file);
            parsed.push(Parsed::Types(TypesFile {
                enums: vec![enum_decl(decl)?],
                consts: Vec::new(),
            }));
        }
        let consts = schema
            .consts
            .iter()
            .map(|c| const_decl(c, &names))
            .collect::<Result<Vec<_>, _>>()?;
        files.push("");
        parsed.push(Parsed::Types(TypesFile {
            enums: Vec::new(),
            consts,
        }));

        let mut clauses = Clauses::new(&files, &parsed, &Scope(schema.default_limit)).map_err(|e| e.message)?;
        if let Some(clauses) = &mut clauses {
            clauses.assume_consts(schema.consts.iter().map(|c| c.name));
        }
        Ok(Validator {
            clauses,
            names,
            written,
        })
    }

    /// Sets the most nodes that the default of an omitted argument may have, in place of that of the schema, as a
    /// reader that is given another limit does.
    pub fn set_default_limit(&mut self, limit: usize) {
        if let Some(clauses) = &mut self.clauses {
            clauses.set_default_limit(limit);
        }
    }

    /// Validates a value of the type, from the inside out, and stops at the first clause that fails.
    pub fn validate(&mut self, value: &Value, ty: &Type) -> Result<(), Violation> {
        let Some(clauses) = &mut self.clauses else {
            return Ok(());
        };
        let names = &self.names;
        let value = show_names(value, &|name| names.get(name).map_or(name, String::as_str).to_string());
        let ty: Ty = instantiate(&ast_type(ty), &[], &[]);
        clauses.validate(&value, Some(ty), "").map_err(|diagnostic| {
            let (condition, steps) = clauses.take_failure();
            let show = |text: &str| {
                self.written
                    .iter()
                    .fold(text.to_string(), |text, (name, shown)| text.replace(name, shown))
            };
            Violation {
                message: show(&diagnostic.message),
                note: diagnostic.note.as_deref().map(show),
                pos: diagnostic.pos,
                condition,
                steps,
            }
        })
    }
}

/// What the gathering of the declarations asks for. Every const of a schema is given its type.
struct Scope(usize);

impl ConstScope for Scope {
    fn default_limit(&self) -> usize {
        self.0
    }

    fn inferred(&self, _: &str) -> Option<(&Ty, usize)> {
        None
    }
}

/// The position of a part of a declaration that is made from a schema, which no message shows.
const NOWHERE: Pos = Pos { line: 1, col: 1 };

fn type_params(names: &[&str]) -> Vec<TypeParam> {
    names
        .iter()
        .map(|name| TypeParam {
            name: name.to_string(),
            pos: NOWHERE,
            underscore: name.starts_with('_'),
        })
        .collect()
}

fn ast_type(ty: &Type) -> AstType {
    match ty {
        Type::Named(name, args) => AstType::Ref {
            name: name.to_string(),
            pos: NOWHERE,
            args: args.iter().map(ast_type).collect(),
        },
        Type::Array(element) => AstType::Array(Box::new(ast_type(element))),
        Type::Record(fields) => AstType::Record(ast_fields(fields)),
    }
}

fn ast_fields(fields: &[(&str, Type)]) -> Vec<Field> {
    fields
        .iter()
        .map(|(name, ty)| Field {
            name: name.to_string(),
            pos: NOWHERE,
            ty: ast_type(ty),
        })
        .collect()
}

fn enum_decl(decl: &Enum) -> Result<EnumDecl, String> {
    let variants = decl
        .constructors
        .iter()
        .map(|constructor| {
            let body = match &constructor.body {
                Body::Unit => VariantBody::Unit,
                Body::Record(fields) => VariantBody::Record(ast_fields(fields)),
                Body::Tuple(parameters) => VariantBody::Tuple(
                    parameters
                        .iter()
                        .map(|(name, ty)| Parameter {
                            name: name.map(str::to_string),
                            pos: NOWHERE,
                            ty: ast_type(ty),
                        })
                        .collect(),
                ),
                Body::Array(element) => VariantBody::Array(ast_type(element)),
            };
            let mut variant = Variant {
                name: constructor.name.to_string(),
                pos: NOWHERE,
                body,
                where_clause: None,
            };
            if let Some(condition) = &constructor.condition {
                let clause = WhereClause {
                    text: condition.text.to_string(),
                    pos: Pos {
                        line: condition.line,
                        col: condition.col,
                    },
                    names: condition.names.iter().map(|n| n.to_string()).collect(),
                };
                variant.where_clause = Some(clause);
            }
            Ok(variant)
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(EnumDecl {
        name: decl.name.to_string(),
        pos: NOWHERE,
        params: type_params(decl.params),
        variants,
    })
}

fn const_decl(constant: &Const, names: &HashMap<String, String>) -> Result<ConstDecl, String> {
    let text = format!("{};", constant.value);
    let mut values = parse_values(&text).map_err(|e| format!("The const {}: {}", constant.name, e.message))?;
    let (Some(value), true) = (values.pop(), values.is_empty()) else {
        return Err(format!("The const {} does not have one value", constant.name));
    };
    Ok(ConstDecl {
        name: constant.name.to_string(),
        pos: NOWHERE,
        params: type_params(constant.params),
        ty: Some(ast_type(&constant.ty)),
        value: show_names(&value, &|name| names.get(name).map_or(name, String::as_str).to_string()),
    })
}

#[cfg(test)]
mod tests;
