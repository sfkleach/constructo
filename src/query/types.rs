//! What a typed query is given: the declarations that it knows, which are the evaluator's, and the values.

pub use constructo_runtime::query::types::*;

use crate::ast::Value;
use crate::typecheck::Ty;

/// What the run of a typed query is given, once every value has been checked.
pub struct QueryInputs<'s> {
    pub types: Types,
    /// Each value, resolved, with the index of its source and the type that the check inferred for it, which is `None`
    /// with `--type`, or if the type was too large to work out.
    pub values: Vec<(usize, Value, Option<Ty>)>,
    /// The type of every value, if `--type` gave one.
    pub target: Option<Ty>,
    /// The constructor names of the query, resolved, in the order in which they are written.
    pub names: Vec<String>,
    /// The index that the values that the query makes are shown as if they were in, which is that of its names.
    pub names_source: usize,
    pub source_names: Vec<String>,
    /// Writes one canonical name as the source with the index writes it: bare, else through a group, else in full.
    pub write: &'s dyn Fn(usize, &str) -> String,
}
