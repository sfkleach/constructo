//! Evaluates a query over a lazy stream of values.
//!
//! What the query itself fixes has been checked by `check` before this runs. Here every value is checked as it
//! arrives, by its kind, and a mismatch is an error at that value. See the settled questions of
//! `docs/tasks/done/2026-11-15-query-subcommand/query-subcommand.md`.

use super::check::{does_not_fit, not_a_base, Fixed, Part};
use super::number::{self, kind_of};
use super::parser::QUERY_NAME;
use super::syntax::*;
use super::temporal;
use super::types::{
    in_doubt, in_doubt_as_part, known, number_type, open, outline, settled, unknown, unmarked, untouched, vague,
    widenable, Agreement, TypeArguments, Types,
};
use crate::ast::{Argument, Member, TaggedBody, Type, Value, ValueKind, VariantBody};
use crate::diagnostics::{Diagnostic, Pos};
use crate::typing::TemporalType;
use crate::typing::{bind_arguments, Ty};
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub mod where_check;

/// A value with where it came from: the name of its source and, through its position, where it is in that source.
#[derive(Debug, Clone)]
pub struct Item {
    pub value: Value,
    pub src: Rc<str>,
    /// Whether the value is a literal of the query, or made only from literals, which adapts to the kind of number it
    /// meets, as `1` does in `m.count + 1`.
    pub lit: bool,
    /// The type of the value, when the query is typed and the type is known.
    pub ty: Option<Ty>,
    /// The index of the source that the value is in, which says how its names are shown. A value that the query makes
    /// is shown as if it were in the source of the query's names.
    pub file: usize,
    /// Where the parts of the value came from, for those that did not come from `src` and `file`.
    pub parts: Parts,
}

/// Where a part of a value came from. A value that the query builds, such as `[n.yes, n.no]`, can hold parts of its
/// inputs, and an error at one of them names the file that the part is in, not the query.
#[derive(Debug, Clone, PartialEq)]
pub struct Origin {
    pub src: Rc<str>,
    pub file: usize,
    /// Where its own parts came from, for those that did not come from its `src` and `file`.
    pub parts: Parts,
}

/// Where each of the parts of a value came from, in the order of its elements, members or arguments: `None` for a
/// part that came from where the value did. `None` as a whole if every part did, which is the usual case.
pub type Parts = Option<Rc<Vec<Option<Origin>>>>;

/// What a typed query knows of the types, while it runs.
pub struct Typing {
    pub types: Types,
    pub names_source: usize,
    /// The nodes of the value of each const that a walk has counted, so that a const that is used many times, or that
    /// other consts refer to, is counted once.
    pub const_nodes: RefCell<HashMap<String, usize>>,
    /// Whether it is an error if a type is needed to tell whether the parts of a value agree, and is not known. It is
    /// not in a `where`, which has been checked with its type parameters left open, and which writes nothing that it
    /// makes, so a value is not refused only for having a large type.
    pub must_tell: bool,
}

thread_local! {
    static TYPING: RefCell<Option<Rc<Typing>>> = const { RefCell::new(None) };
}

/// Runs `f` with the types that a typed query knows, or with none for an untyped one.
pub fn with_typing<T>(typing: Option<Rc<Typing>>, f: impl FnOnce() -> T) -> T {
    let saved = TYPING.with(|t| std::mem::replace(&mut *t.borrow_mut(), typing));
    let result = f();
    TYPING.with(|t| *t.borrow_mut() = saved);
    result
}

/// The factor of a walk, when the command line does not give one.
pub const DEFAULT_WALK_FACTOR: usize = 2;

thread_local! {
    static WALK_FACTOR: Cell<usize> = const { Cell::new(DEFAULT_WALK_FACTOR) };
}

/// Runs `f` with the factor that limits a `walk_match`: it may visit at most that many times the number of nodes in
/// the value that it started from.
pub fn with_walk_factor<T>(factor: usize, f: impl FnOnce() -> T) -> T {
    let saved = WALK_FACTOR.with(|w| w.replace(factor));
    let result = f();
    WALK_FACTOR.with(|w| w.set(saved));
    result
}

fn walk_factor() -> usize {
    WALK_FACTOR.with(|w| w.get())
}

fn typing() -> Option<Rc<Typing>> {
    TYPING.with(|t| t.borrow().clone())
}

/// Why a query stopped.
#[derive(Debug)]
pub enum Failure {
    /// An error in the inputs or at a value: exit code 1.
    Error(Diagnostic),
    /// A problem with how the inputs are found, such as a file that cannot be read: exit code 2. The message has been
    /// made, with no `ERROR:` in front.
    Input(String),
}

pub type Stream = Box<dyn Iterator<Item = Result<Item, Failure>>>;

/// The result of an expression: one value, or a lazy stream of them.
pub enum Val {
    One(Item),
    Many(Stream),
}

/// The names that patterns have bound, innermost first.
#[derive(Clone, Default)]
pub struct Env(Option<Rc<Binding>>);

struct Binding {
    name: String,
    item: Item,
    next: Env,
}

impl Env {
    fn with(&self, name: &str, item: Item) -> Env {
        Env(Some(Rc::new(Binding {
            name: name.to_string(),
            item,
            next: self.clone(),
        })))
    }

    fn get(&self, name: &str) -> Option<&Item> {
        let mut at = &self.0;
        while let Some(binding) = at {
            if binding.name == name {
                return Some(&binding.item);
            }
            at = &binding.next.0;
        }
        None
    }
}

type R<T> = Result<T, Failure>;

fn at_item<T>(item: &Item, message: impl Into<String>) -> R<T> {
    Err(Failure::Error(Diagnostic::new(&item.src, item.value.pos, message)))
}

fn at_query<T>(pos: Pos, message: impl Into<String>) -> R<T> {
    Err(Failure::Error(Diagnostic::new(QUERY_NAME, pos, message)))
}

fn query_src() -> Rc<str> {
    Rc::from(QUERY_NAME)
}

/// Makes an item of a value that the query built.
fn made(kind: ValueKind, pos: Pos, src: &Rc<str>, lit: bool) -> Item {
    Item {
        value: Value { pos, kind },
        src: src.clone(),
        lit,
        ty: None,
        file: names_file(),
        parts: None,
    }
}

/// The source whose names a value that the query makes is shown with.
fn names_file() -> usize {
    typing().map_or(0, |t| t.names_source)
}

/// Where an item came from, as a part of a value whose own source is `src` and `file`: `None` if it came from there
/// too and has no parts from anywhere else.
fn origin_in(item: &Item, src: &Rc<str>, file: usize) -> Option<Origin> {
    relative(origin(item), src, file)
}

/// Where an item came from.
fn origin(item: &Item) -> Origin {
    Origin {
        src: item.src.clone(),
        file: item.file,
        parts: item.parts.clone(),
    }
}

/// An origin as the origin of a part of a value whose own source is `src` and `file`: `None` if it is that source with
/// no parts from anywhere else.
fn relative(origin: Origin, src: &Rc<str>, file: usize) -> Option<Origin> {
    if origin.parts.is_none() && origin.src == *src && origin.file == file {
        None
    } else {
        Some(origin)
    }
}

/// The parts of a value with these origins, which is `None` if they all came from where the value did.
fn parts_of(origins: Vec<Option<Origin>>) -> Parts {
    if origins.iter().all(Option::is_none) {
        None
    } else {
        Some(Rc::new(origins))
    }
}

/// The parts of a value whose source is `src` and `file`, built from these items in order.
fn parts_from<'a>(items: impl IntoIterator<Item = &'a Item>, src: &Rc<str>, file: usize) -> Parts {
    parts_of(items.into_iter().map(|i| origin_in(i, src, file)).collect())
}

/// Where the part at `index` of an item came from, which is where the item came from unless its `parts` say otherwise.
fn origin_of_part(of: &Item, index: usize) -> Origin {
    match of
        .parts
        .as_ref()
        .and_then(|parts| parts.get(index))
        .and_then(Clone::clone)
    {
        Some(origin) => origin,
        None => Origin {
            src: of.src.clone(),
            file: of.file,
            parts: None,
        },
    }
}

/// The part of an item at `index` among its elements, members or arguments, which is `value`.
fn part(of: &Item, index: usize, value: &Value) -> Item {
    typed_part(of, index, value, None)
}

/// The type of a value that is found where a type is expected. If that type is not known, the value tells no more than
/// its own constructor or kind: an `Empty` may be a `Box<Nat>`, and a `1` may be a `Float`. It is `None` if nothing
/// fixes the type.
fn type_found(ty: Ty, value: &Value) -> Option<Ty> {
    if !vague(&ty) {
        return Some(ty).filter(known);
    }
    Some(outline(value, |name| widenable(&tagged_type(name, true))))
}

/// The part of an item at `index` among its elements, members or arguments, which is `value`, with its type if the
/// types give it.
fn typed_part(of: &Item, index: usize, value: &Value, ty: Option<Ty>) -> Item {
    let Origin { src, file, parts } = origin_of_part(of, index);
    Item {
        value: value.clone(),
        src,
        lit: of.lit,
        ty: ty.and_then(|ty| type_found(ty, value)),
        file,
        parts,
    }
}

/// A value that belongs with an item but is not one of its parts, such as the default of an argument that was left
/// out, which is reported where the item is.
fn beside(of: &Item, value: &Value, ty: Option<Ty>) -> Item {
    Item {
        value: value.clone(),
        src: of.src.clone(),
        lit: of.lit,
        ty: ty.and_then(|ty| type_found(ty, value)),
        file: of.file,
        parts: None,
    }
}

fn tagged(name: &str, body: Option<TaggedBody>) -> ValueKind {
    ValueKind::Tagged {
        name: name.to_string(),
        body,
    }
}

/// The names that the types give the `Bool` and the `Option` of the prelude.
const PRELUDE_BOOL: &str = "Bool@constructo.prelude";
const PRELUDE_OPTION: &str = "Option@constructo.prelude";

fn boolean(b: bool, pos: Pos) -> Item {
    made(tagged(if b { "true" } else { "false" }, None), pos, &query_src(), false)
}

/// The type of an item as far as it is known. One that was not recorded is worked out from the value, but not from
/// what is inside it, so that the cost does not depend on the size of the value.
fn type_of(item: &Item) -> Ty {
    if let Some(ty) = &item.ty {
        return ty.clone();
    }
    if let Some((kind, _)) = num(item) {
        return number_type(kind);
    }
    match &item.value.kind {
        ValueKind::Str(_) => Ty::Str,
        ValueKind::Regex(_) => Ty::Regex,
        ValueKind::Array(items) => Ty::Array(Rc::new(if items.is_empty() { open() } else { unknown() })),
        ValueKind::Record(members) => {
            let fields = members.iter().map(|m| (m.name.clone(), unknown())).collect();
            Ty::Record(Rc::new(fields))
        }
        ValueKind::Tagged { name, body } => tagged_type(name, body.is_some()),
        kind => TemporalType::of(kind).map_or_else(unknown, Ty::Temporal),
    }
}

/// The type of a value with a name, as far as the name tells.
fn tagged_type(name: &str, has_body: bool) -> Ty {
    let typing = typing();
    let types = typing.as_ref().map(|t| &t.types);
    if let Some((_, ty)) = types.and_then(|types| types.constant(name)) {
        return ty.clone().unwrap_or_else(unknown);
    }
    // Nothing fixes the type arguments of a constructor without a body.
    let arg = if has_body { unknown() } else { open() };
    if let Some((decl, _)) = types.and_then(|types| types.ctor(name)) {
        return Ty::Enum(decl.name.clone(), Rc::new(vec![arg; decl.params.len()]));
    }
    match canonical(name) {
        "true" | "false" => Ty::Enum(PRELUDE_BOOL.to_string(), Rc::new(Vec::new())),
        "Some" | "None" => Ty::Enum(PRELUDE_OPTION.to_string(), Rc::new(vec![arg])),
        _ => unknown(),
    }
}

fn some(item: Item) -> Item {
    let pos = item.value.pos;
    let src = item.src.clone();
    let file = item.file;
    // The Option is put where what it holds came from, so only the parts of what it holds need recording.
    let parts = parts_from([&item], &src, file);
    // The Option keeps the type of what it holds, so that it is known again when it is taken out.
    let ty = option_type(type_of(&item));
    let arg = Argument {
        name: None,
        pos,
        value: item.value,
    };
    let mut result = made(tagged("Some", Some(TaggedBody::Tuple(vec![arg]))), pos, &src, false);
    result.file = file;
    result.ty = ty;
    result.parts = parts;
    result
}

fn none(pos: Pos) -> Item {
    let mut none = made(tagged("None", None), pos, &query_src(), false);
    none.ty = option_type(open());
    none
}

/// The type of an Option, in a typed query. An untyped one records no type, since its `update` checks none and could
/// leave one that is no longer right.
fn option_type(of: Ty) -> Option<Ty> {
    typing().map(|_| Ty::Enum(PRELUDE_OPTION.to_string(), Rc::new(vec![of])))
}

/// The name of a constructor or const of the prelude, with `true` and `True` made one, and `null` and `None`, since
/// the prelude declares each const as the other.
pub fn canonical(name: &str) -> &str {
    match name.strip_suffix("@constructo.prelude").unwrap_or(name) {
        "True" => "true",
        "False" => "false",
        "null" => "None",
        other => other,
    }
}

/// A name as a message shows it, without the project that a typed query resolved it to.
fn shown(name: &str) -> &str {
    name.split('@').next().unwrap_or(name)
}

/// Describes the kind of a value for a message.
pub fn describe(value: &Value) -> String {
    match &value.kind {
        ValueKind::Nat(_) => "a Nat".to_string(),
        ValueKind::Int(_) => "an Int".to_string(),
        ValueKind::Float(_) => "a Float".to_string(),
        ValueKind::Str(_) => "a String".to_string(),
        ValueKind::Date { .. } => "a Date".to_string(),
        ValueKind::TimeOfDay { .. } => "a TimeOfDay".to_string(),
        ValueKind::DateTime { .. } => "a DateTime".to_string(),
        ValueKind::OffsetDateTime { .. } => "an OffsetDateTime".to_string(),
        ValueKind::Regex(_) => "a Regex".to_string(),
        ValueKind::Array(_) => "an array".to_string(),
        ValueKind::Record(_) => "a record".to_string(),
        ValueKind::Tagged { name, .. } if matches!(canonical(name), "true" | "false") => "a Bool".to_string(),
        ValueKind::Tagged { name, .. } if crate::query::is_const_name(name) => format!("the const {}", shown(name)),
        ValueKind::Tagged { name, .. } => format!("the constructor {}", shown(name)),
    }
}

/// Describes an item, with the kind of a number that its type gives it.
fn describe_item(item: &Item) -> String {
    match num(item) {
        Some((NumKind::Int, _)) => "an Int".to_string(),
        Some((kind, _)) => format!("a {}", kind.name()),
        None => describe(&item.value),
    }
}

/// Describes the type of a value for a message in which only what is inside it is wrong.
fn describe_type(ty: &Ty) -> String {
    match ty {
        Ty::Int => "an Int".to_string(),
        Ty::Nat | Ty::Float | Ty::Str | Ty::Regex => format!("a {}", ty_text(ty)),
        Ty::Temporal(TemporalType::OffsetDateTime) => format!("an {}", ty_text(ty)),
        Ty::Temporal(_) => format!("a {}", ty_text(ty)),
        Ty::Enum(name, _) if name == PRELUDE_BOOL => "a Bool".to_string(),
        ty if known(ty) => format!("a value of {}", ty_text(ty)),
        _ => "a value".to_string(),
    }
}

/// Describes a new value that does not fit the type of its place, with its type arguments if only those are wrong.
fn describe_unfit(new: &Item, at: &Ty) -> String {
    match (type_of(new), at) {
        (ty @ Ty::Enum(..), Ty::Enum(at, _)) if matches!(&ty, Ty::Enum(name, _) if name == at) => describe_type(&ty),
        _ => describe_item(new),
    }
}

fn as_bool(item: &Item) -> R<bool> {
    let item = &deref(item)?;
    if let ValueKind::Tagged { name, body: None } = &item.value.kind {
        match canonical(name) {
            "true" => return Ok(true),
            "false" => return Ok(false),
            _ => {}
        }
    }
    at_item(item, format!("Expected a Bool but found {}", describe(&item.value)))
}

fn number(item: &Item) -> Option<&str> {
    num(item).map(|(_, text)| text)
}

/// The kind and text of a number. The kind is the one that the type gives it, if that is known, so that a `5` in a
/// `Float` field is a `Float`, and otherwise the one that its text gives it.
fn num(item: &Item) -> Option<(NumKind, &str)> {
    let text = match &item.value.kind {
        ValueKind::Nat(t) | ValueKind::Int(t) | ValueKind::Float(t) => t.as_str(),
        _ => return None,
    };
    let kind = match &item.ty {
        Some(Ty::Nat) => NumKind::Nat,
        Some(Ty::Int) => NumKind::Int,
        Some(Ty::Float) => NumKind::Float,
        _ => kind_of(text),
    };
    Some((kind, text))
}

fn num_value(text: String, pos: Pos, src: &Rc<str>, lit: bool) -> Item {
    let kind = match kind_of(&text) {
        NumKind::Nat => ValueKind::Nat(text),
        NumKind::Int => ValueKind::Int(text),
        NumKind::Float => ValueKind::Float(text),
    };
    made(kind, pos, src, lit)
}

/// Whether a literal of one kind can stand for a number of another, as a literal adapts in Rust.
fn widens(from: NumKind, to: NumKind) -> bool {
    matches!(
        (from, to),
        (NumKind::Nat, NumKind::Int) | (NumKind::Nat, NumKind::Float) | (NumKind::Int, NumKind::Float)
    )
}

/// Refuses a number whose kind is not known, as of a `1` beside a `2.5` in a value whose type is too large to work out.
/// The text does not tell, and `/` and `+` give other results for a `Float` than for a `Nat`.
fn kind_told(item: &Item) -> R<()> {
    if num(item).is_none() || !item.ty.as_ref().is_some_and(vague) || !typing().is_some_and(|t| t.must_tell) {
        return Ok(());
    }
    let text = number(item).expect("checked");
    at_item(item, cannot_tell(&format!("{} is a Float or a whole number", text)))
}

/// Brings two numbers to one kind, adapting a literal to the other's kind. Two values of different kinds are an error
/// at the value that is not a literal, which suggests the cast.
fn unify(a: &Item, b: &Item, verb: &str) -> R<(NumKind, String, String)> {
    kind_told(a)?;
    kind_told(b)?;
    let ((ka, ta), (kb, tb)) = (num(a).expect("checked"), num(b).expect("checked"));
    if ka == kb {
        return Ok((ka, ta.to_string(), tb.to_string()));
    }
    if a.lit && widens(ka, kb) {
        let ta = number::cast(ta, kb).map_err(|m| Failure::Error(Diagnostic::new(&a.src, a.value.pos, m)))?;
        return Ok((kb, ta, tb.to_string()));
    }
    if b.lit && widens(kb, ka) {
        let tb = number::cast(tb, ka).map_err(|m| Failure::Error(Diagnostic::new(&b.src, b.value.pos, m)))?;
        return Ok((ka, ta.to_string(), tb));
    }
    let (blamed, mine, other) = if a.lit && !b.lit { (b, kb, ka) } else { (a, ka, kb) };
    let text = number(blamed).expect("checked");
    at_item(
        blamed,
        format!(
            "{} is a {} and is {} a {}; cast it with `as {}`",
            text,
            mine.name(),
            verb,
            other.name(),
            other.name()
        ),
    )
}

fn num_error(item: &Item) -> impl Fn(String) -> Failure + '_ {
    move |m| Failure::Error(Diagnostic::new(&item.src, item.value.pos, m))
}

/// Evaluates an expression. `values` holds the stream of the inputs until `#values` takes it.
pub fn eval(expr: &Expr, env: &Env, values: &mut Option<Stream>) -> R<Val> {
    let pos = expr.pos;
    let one = |item: Item| Ok(Val::One(item));
    match &expr.kind {
        ExprKind::Values => match values.take() {
            Some(stream) => Ok(Val::Many(stream)),
            None => at_query(pos, "#values can only be used once"),
        },
        ExprKind::Var(name) => match env.get(name) {
            Some(item) => one(item.clone()),
            None if matches!(name.as_str(), "true" | "false" | "null") => {
                one(made(tagged(name, None), pos, &query_src(), false))
            }
            None => at_query(pos, format!("{} is not bound", name)),
        },
        // A const of the query is followed as a const in the data is, to its value and its type.
        ExprKind::Const(name) => one(deref(&made(tagged(name, None), pos, &query_src(), false))?),
        ExprKind::Lit(lit) => {
            let kind = match lit {
                Lit::Nat(t) => ValueKind::Nat(t.clone()),
                Lit::Int(t) => ValueKind::Int(t.clone()),
                Lit::Float(t) => ValueKind::Float(t.clone()),
                Lit::Str(t) => ValueKind::Str(t.clone()),
                Lit::Fenced(kind) => kind.clone(),
            };
            one(made(kind, pos, &query_src(), true))
        }
        ExprKind::Ctor { name, body } => {
            let typing = typing();
            let decl = typing.as_ref().and_then(|t| t.types.ctor(name)).map(|(decl, _)| decl);
            let mut arguments = decl.map(TypeArguments::new);
            let (body, parts) = match body {
                None => (None, None),
                Some(CtorBody::Record { fields, base }) => {
                    let of = Some((name.as_str(), &mut arguments));
                    let (members, parts, _) = record(fields, base.as_deref(), of, env, values)?;
                    (Some(TaggedBody::Record(members)), parts)
                }
                Some(CtorBody::Tuple(args)) => {
                    let mut out = Vec::new();
                    let mut items = Vec::new();
                    let params = typing.as_ref().and_then(|t| t.types.tuple_params(name, None));
                    for (at, a) in args.iter().enumerate() {
                        let arg = item(&a.value, env, values)?;
                        if let Some((params, tys)) = &params {
                            // The check of the query has bound every argument, so one with no parameter is passed over
                            // only as a defence.
                            let index = match &a.name {
                                None => Some(at),
                                Some(n) => params.iter().position(|p| p.name.as_ref() == Some(n)),
                            };
                            if let Some((index, param)) = index.and_then(|i| Some((i, params.get(i)?))) {
                                let part = Part::Argument(param.name.as_deref(), index);
                                part_fits(name, part, &arg, &tys[index], a.value.pos)?;
                                agrees(&mut arguments, name, part, &type_of(&arg), &param.ty, a.value.pos)?;
                            }
                        }
                        out.push(Argument {
                            name: a.name.clone(),
                            pos: a.pos,
                            value: arg.value.clone(),
                        });
                        items.push(arg);
                    }
                    (
                        Some(TaggedBody::Tuple(out)),
                        parts_from(&items, &query_src(), names_file()),
                    )
                }
                Some(CtorBody::Array(items)) => {
                    let (items, _, parts) = array(items, Some((name.as_str(), &mut arguments)), env, values)?;
                    (Some(TaggedBody::Array(items)), parts)
                }
            };
            let mut ctor = made(tagged(name, body), pos, &query_src(), false);
            ctor.parts = parts;
            if let (Some(arguments), Some(typing)) = (arguments, &typing) {
                if arguments.undecided() && typing.must_tell {
                    let parts = format!("the parts of {} agree with each other", shown(name));
                    return at_query(pos, cannot_tell(&parts));
                }
                ctor.ty = Some(arguments.finish());
            }
            one(ctor)
        }
        ExprKind::Record { fields, base } => {
            let (members, parts, ty) = record(fields, base.as_deref(), None, env, values)?;
            let mut record = made(ValueKind::Record(members), pos, &query_src(), false);
            record.ty = ty;
            record.parts = parts;
            one(record)
        }
        ExprKind::Array(items) => {
            let (items, element, parts) = array(items, None, env, values)?;
            let mut array = made(ValueKind::Array(items), pos, &query_src(), false);
            array.ty = element.map(|t| Ty::Array(Rc::new(t)));
            array.parts = parts;
            one(array)
        }
        ExprKind::Field(of, name) => {
            let of = item(of, env, values)?;
            one(field(&of, name)?)
        }
        ExprKind::Position(of, n) => {
            let of = item(of, env, values)?;
            one(position(&of, *n)?)
        }
        ExprKind::Index(of, index) => {
            let of = item(of, env, values)?;
            let index = item(index, env, values)?;
            one(element(&of, &index)?)
        }
        ExprKind::Method { receiver, name, args } => {
            if matches!(receiver.kind, ExprKind::Range { .. }) {
                return range_method(receiver, name, args, pos, env, values);
            }
            let receiver = eval(receiver, env, values)?;
            match receiver {
                Val::Many(stream) => stream_method(stream, name, args, pos, env, values),
                Val::One(item) => value_method(item, name, args, pos, env, values),
            }
        }
        ExprKind::Closure(_) => at_query(pos, "A closure can only be the argument of a method"),
        // The checks refuse a range anywhere but where `in` and a method of a range handle it, so this is only a
        // defence against a path that skips the checks.
        ExprKind::Range { .. } => at_query(pos, super::check::RANGE_NOT_A_VALUE),
        ExprKind::Unary(op, operand) => {
            let operand = deref(&item(operand, env, values)?)?;
            match op {
                UnOp::Not => one(boolean(!as_bool(&operand)?, pos)),
                UnOp::Neg => {
                    kind_told(&operand)?;
                    let Some((kind, text)) = num(&operand) else {
                        return at_item(
                            &operand,
                            format!("Expected a number but found {}", describe(&operand.value)),
                        );
                    };
                    // A literal Nat that is negated is an Int literal, as `- 5` is `-5`.
                    let text = if operand.lit && kind == NumKind::Nat {
                        format!("-{}", text)
                    } else {
                        number::negate(text, kind).map_err(num_error(&operand))?
                    };
                    one(num_value(text, operand.value.pos, &operand.src, operand.lit))
                }
            }
        }
        ExprKind::Binary(op, left, right) => binary(*op, left, right, pos, env, values),
        ExprKind::Cast(operand, to) => {
            let operand = deref(&item(operand, env, values)?)?;
            let Some((kind, text)) = num(&operand) else {
                return at_item(
                    &operand,
                    format!("Only a number can be cast, and this is {}", describe(&operand.value)),
                );
            };
            // A cast to the same kind keeps the text of the number. Its type may not have been known, and now it is.
            if kind == *to {
                let ty = Some(number_type(*to));
                return one(Item {
                    lit: false,
                    ty,
                    ..operand
                });
            }
            let text = number::cast(text, *to).map_err(num_error(&operand))?;
            one(num_value(text, operand.value.pos, &operand.src, false))
        }
        ExprKind::If { branches, otherwise } => {
            for (cond, then) in branches {
                if as_bool(&item(cond, env, values)?)? {
                    return branch(then, expr, env, values);
                }
            }
            branch(otherwise, expr, env, values)
        }
        ExprKind::Match { scrutinee, arms } => {
            let subject = item(scrutinee, env, values)?;
            for arm in arms {
                let Some(inner) = bind(&arm.pattern, &subject, env)? else {
                    continue;
                };
                if let Some(guard) = &arm.guard {
                    if !as_bool(&item(guard, &inner, &mut None)?)? {
                        continue;
                    }
                }
                return branch(&arm.body, expr, &inner, values);
            }
            at_item(&subject, "No arm of the match matches this value")
        }
        ExprKind::Matches(subject, pattern) => {
            let subject = item(subject, env, values)?;
            one(boolean(bind(pattern, &subject, env)?.is_some(), pos))
        }
        ExprKind::Assign { .. } => at_query(pos, "An assignment is only allowed in the closure of update"),
    }
}

/// Evaluates the branch of an `if` or a `match`, and checks that what it gives agrees with what the other branches
/// fix, which the check before any data was read could not see.
fn branch(chosen: &Expr, whole: &Expr, env: &Env, values: &mut Option<Stream>) -> R<Val> {
    let result = eval(chosen, env, values)?;
    let Val::One(found) = result else { return Ok(result) };
    let others: Vec<&Expr> = match &whole.kind {
        ExprKind::If { branches, otherwise } => branches
            .iter()
            .map(|(_, b)| b)
            .chain(std::iter::once(&**otherwise))
            .collect(),
        ExprKind::Match { arms, .. } => arms.iter().map(|a| &a.body).collect(),
        _ => Vec::new(),
    };
    let mut common = fixed_of(&found);
    for other in others {
        if let Some(fixed) = super::check::fixed_kind(other) {
            kind_told(&found)?;
            match merge(common, fixed) {
                Some(merged) => common = merged,
                None => {
                    return at_item(
                        &found,
                        format!(
                            "This branch gives {}, but another gives {}, and they have no common type",
                            describe_item(&found),
                            fixed.describe()
                        ),
                    )
                }
            }
        }
    }
    // A literal takes the kind that the branches have in common, as the check found it.
    Ok(Val::One(adapt(found, common)?))
}

/// Evaluates an expression that must give one value.
fn item(expr: &Expr, env: &Env, values: &mut Option<Stream>) -> R<Item> {
    match eval(expr, env, values)? {
        Val::One(item) => Ok(item),
        Val::Many(_) => at_query(
            expr.pos,
            "This is an iterator, which cannot be a value here; use .collect() to make an array of it",
        ),
    }
}

/// The constructor that is being built from the parts in hand, if they are not those of a bare record or array, with
/// what the parts so far say of its type arguments.
type Building<'a, 'd> = Option<(&'a str, &'a mut Option<TypeArguments<'d>>)>;

/// The elements of an array that the query builds, with the type of its elements when the types of the elements tell
/// it, and where they came from.
fn array(items: &[Expr], of: Building, env: &Env, values: &mut Option<Stream>) -> R<(Vec<Value>, Option<Ty>, Parts)> {
    let mut out: Vec<Item> = Vec::new();
    let bare = of.is_none();
    let typing = typing();
    let mut declared = of.and_then(|(ctor, arguments)| {
        let types = &typing.as_ref()?.types;
        let VariantBody::Array(of) = &types.ctor(ctor)?.1.body else {
            return None;
        };
        Some((ctor, arguments, types.ctor_element(ctor, None)?, of))
    });
    for e in items {
        let element = item(e, env, values)?;
        if let Some((ctor, arguments, ty, of)) = &mut declared {
            part_fits(ctor, Part::Element, &element, ty, e.pos)?;
            agrees(arguments, ctor, Part::Element, &type_of(&element), of, e.pos)?;
        }
        out.push(element);
    }
    let common = common_kind(&out)?;
    let mut adapted = Vec::new();
    for item in out {
        adapted.push(match common {
            Some(common) => adapt(item, common)?,
            None => item,
        });
    }
    // The elements of a constructor have been compared with its declaration.
    let element = match items.first() {
        Some(first) if bare => element_of(&adapted, first.pos)?,
        _ if bare => Some(open()),
        _ => None,
    };
    let parts = parts_from(&adapted, &query_src(), names_file());
    Ok((adapted.into_iter().map(|i| i.value).collect(), element, parts))
}

/// The type of the elements of an array of the items: the one that has room for all of their types, as for `[1, 2.5]`
/// in the types, so that an [Int] and a [Float] make a [[Float]]. A number without a type has the kind of its text. In
/// a typed query it is an error if there is no such type, or if it cannot be told. In an untyped one, which knows few
/// types, the type is left unknown.
fn element_of(items: &[Item], pos: Pos) -> R<Option<Ty>> {
    let mut common = Agreement::default();
    let typing = typing();
    for item in items {
        let ty = type_of(item);
        if common.add(&ty).is_ok() {
            continue;
        }
        if typing.is_none() {
            return Ok(None);
        }
        return at_item(
            item,
            unlike_elements(&describe_type(&ty), &describe_type(common.seen())),
        );
    }
    if common.undecided() && typing.is_some_and(|t| t.must_tell) {
        return at_query(pos, cannot_tell("the elements of this array have a common type"));
    }
    Ok(Some(common.finish()))
}

/// The message for an array whose elements have no common type.
fn unlike_elements(this: &str, other: &str) -> String {
    format!(
        "An array's elements must have a common type, but this is {} and another is {}",
        this, other
    )
}

/// The message for a check that needs a type that is not known.
fn cannot_tell(whether: &str) -> String {
    format!(
        "Cannot tell whether {}, because a type is too large to work out; give the type of the values with --type, \
         or raise --infer-limit",
        whether
    )
}

/// Checks that the elements of an array have a common type, as far as their kinds can tell: numbers of one kind (a
/// literal adapting), or all strings, or all records, and so on. Constructors are not told apart without the types.
fn common_kind(items: &[Item]) -> R<Option<Fixed>> {
    let mut common: Option<Fixed> = None;
    for item in items {
        if items.len() > 1 {
            kind_told(item)?;
        }
        let fixed = fixed_of(item);
        common = Some(match common {
            None => fixed,
            Some(so_far) => match merge(so_far, fixed) {
                Some(merged) => merged,
                None => return at_item(item, unlike_elements(&describe_item(item), &so_far.describe())),
            },
        });
    }
    Ok(common)
}

/// What an item fixes about its type, with the kind of a number that its type gives it.
fn fixed_of(item: &Item) -> Fixed {
    match num(item) {
        Some((kind, _)) => Fixed::Num(kind, item.lit),
        None => Fixed::of(&item.value),
    }
}

/// The kind that two have in common, if they have one: a literal number gives way to the kind that it meets, and two
/// literals keep the wider of their kinds.
fn merge(a: Fixed, b: Fixed) -> Option<Fixed> {
    match (a, b) {
        (Fixed::Num(x, lx), Fixed::Num(y, ly)) => {
            if x == y {
                Some(Fixed::Num(x, lx && ly))
            } else if lx && widens(x, y) {
                Some(Fixed::Num(y, ly))
            } else if ly && widens(y, x) {
                Some(Fixed::Num(x, lx))
            } else {
                None
            }
        }
        (a, b) if a == b => Some(a),
        _ => None,
    }
}

/// A literal number converted to the kind that it has in common with others. Anything else is unchanged.
fn adapt(item: Item, common: Fixed) -> R<Item> {
    let Fixed::Num(to, _) = common else { return Ok(item) };
    match num(&item) {
        Some((kind, text)) if item.lit && kind != to => {
            let text = number::cast(text, to).map_err(num_error(&item))?;
            Ok(num_value(text, item.value.pos, &item.src, true))
        }
        _ => Ok(item),
    }
}

/// The members of a record that the query builds: the base's, if there is one, with the fields that are given
/// replacing them or added, and where they came from. The type is that of a bare record, in a typed query.
fn record(
    fields: &[FieldInit],
    base: Option<&Expr>,
    of: Building,
    env: &Env,
    values: &mut Option<Stream>,
) -> R<(Vec<Member>, Parts, Option<Ty>)> {
    let (src, file) = (query_src(), names_file());
    let (ctor, mut arguments) = of.unzip();
    let base = match base {
        Some(base) => Some((item(base, env, values)?, base.pos)),
        None => None,
    };
    let (mut members, mut origins): (Vec<Member>, Vec<Option<Origin>>) = match &base {
        None => (Vec::new(), Vec::new()),
        Some((base, _)) => {
            // A member of the base comes from wherever it came from in the base.
            let from_base = |ms: &Vec<Member>| {
                let origins = (0..ms.len())
                    .map(|at| relative(origin_of_part(base, at), &src, file))
                    .collect();
                (ms.clone(), origins)
            };
            match (&base.value.kind, ctor) {
                (ValueKind::Record(ms), None) => from_base(ms),
                (
                    ValueKind::Tagged {
                        name,
                        body: Some(TaggedBody::Record(ms)),
                    },
                    Some(ctor),
                ) if name == ctor => from_base(ms),
                (_, Some(ctor)) => return at_item(base, not_a_base(shown(ctor), &describe(&base.value))),
                (_, None) => {
                    return at_item(
                        base,
                        format!(
                            "The base of {{ .. }} must be a record, but this is {}",
                            describe(&base.value)
                        ),
                    )
                }
            }
        }
    };
    let typing = typing();
    let types = typing.as_ref().map(|t| &t.types);
    let declared = ctor.and_then(|ctor| types?.ctor_fields(ctor, None));
    let of = match ctor
        .and_then(|ctor| types?.ctor(ctor))
        .map(|(_, variant)| &variant.body)
    {
        Some(VariantBody::Record(of)) => of.as_slice(),
        _ => &[],
    };
    // The types of the members of a bare record, in their order. Those of a base come from its type.
    let mut member_types: Vec<Ty> = match &base {
        Some((base, _)) if ctor.is_none() => members
            .iter()
            .map(|m| field_type(base, &m.name).unwrap_or_else(unknown))
            .collect(),
        _ => Vec::new(),
    };
    for f in fields {
        let given = item(&f.value, env, values)?;
        // The check of the query has refused a field that is not declared, so only the types are left to compare.
        let ty = declared.iter().flatten().zip(of).find(|((name, _), _)| *name == f.name);
        if let (Some(ctor), Some(arguments), Some(((_, ty), of))) = (ctor, &mut arguments, ty) {
            let part = Part::Field(&f.name);
            part_fits(ctor, part, &given, ty, f.value.pos)?;
            agrees(arguments, ctor, part, &type_of(&given), &of.ty, f.value.pos)?;
        }
        let origin = origin_in(&given, &src, file);
        match members.iter().position(|m| m.name == f.name) {
            Some(at) => {
                if ctor.is_none() {
                    member_types[at] = type_of(&given);
                }
                members[at].value = given.value;
                origins[at] = origin;
            }
            None => {
                if ctor.is_none() {
                    member_types.push(type_of(&given));
                }
                members.push(Member {
                    name: f.name.clone(),
                    pos: f.pos,
                    value: given.value,
                });
                origins.push(origin);
            }
        }
    }
    // The fields that the base supplies have the types that it gives them, and must agree with those that are given.
    if let (Some(ctor), Some(arguments), Some((base, pos))) = (ctor, &mut arguments, &base) {
        let supplied = types.and_then(|types| types.ctor_fields(ctor, Some(&type_of(base))));
        for ((name, ty), of) in supplied.iter().flatten().zip(of) {
            if fields.iter().all(|f| f.name != *name) {
                agrees(arguments, ctor, Part::Field(name), ty, &of.ty, *pos)?;
            }
        }
    }
    let ty = (ctor.is_none() && typing.is_some()).then(|| {
        let names = members.iter().map(|m| m.name.clone());
        Ty::Record(Rc::new(names.zip(member_types).collect()))
    });
    Ok((members, parts_of(origins), ty))
}

/// Whether a value is a reference to a const other than those of the prelude, which cannot be seen into without the
/// types.
fn deref(item: &Item) -> R<Item> {
    let mut at = item.clone();
    // A const can refer to another, but not to itself, so the chain ends; the limit is a defensive check.
    for _ in 0..crate::limits::MAX_TYPED_NESTING {
        let ValueKind::Tagged { name, body: None } = &at.value.kind else {
            return Ok(at);
        };
        if !crate::query::is_const_name(name) || matches!(canonical(name), "true" | "false" | "None") {
            return Ok(at);
        }
        let Some(typing) = typing() else {
            return at_item(
                &at,
                format!(
                    "{} is a const, which cannot be seen into without the types; supply the types",
                    shown(name)
                ),
            );
        };
        let Some((value, ty)) = typing.types.constant(name) else {
            return at_item(&at, format!("{} is not a const that the types declare", shown(name)));
        };
        at = Item {
            value: value.clone(),
            src: at.src.clone(),
            lit: false,
            // The type that the outer const declares wins over the inner's, as `const f: Float = n` makes a Float of
            // a Nat; the inner's applies only where the outer has none.
            ty: at.ty.clone().or_else(|| ty.clone()),
            file: at.file,
            // The value of a const is written in the types, so none of its parts came from anywhere else.
            parts: None,
        };
    }
    at_item(item, "The chain of consts is too long to follow")
}

/// Which parameter of a tuple is wanted: by position, or by name.
#[derive(Clone, Copy)]
enum Param<'a> {
    At(usize),
    Named(&'a str),
}

/// An argument of a tuple constructor. Untyped, only what the text shows can be found: a positional argument by its
/// position, and a named one by its name. Typed, the parameter is found however it was written, and the default is
/// given for one that was left out.
fn argument(of: &Item, ctor: &str, args: &[Argument], param: Param) -> R<Item> {
    if let Some(typing) = typing() {
        if let Some((params, tys)) = typing.types.tuple_params(ctor, of.ty.as_ref()) {
            let index = match param {
                Param::At(n) if n < params.len() => n,
                Param::At(n) => return at_item(of, format!("{} has no parameter {}", shown(ctor), n)),
                Param::Named(name) => match params.iter().position(|p| p.name.as_deref() == Some(name)) {
                    Some(index) => index,
                    None => return at_item(of, format!("{} has no parameter {}", shown(ctor), name)),
                },
            };
            let (targets, _) = bind_arguments(of.value.pos, ctor, &params, args).or_else(|e| at_item(of, e.message))?;
            let ty = tys[index].clone();
            return match targets.iter().position(|t| *t == index) {
                Some(at) => Ok(typed_part(of, at, &args[at].value, Some(ty))),
                None => default_of(of, ty),
            };
        }
    }
    let positional: Vec<(usize, &Argument)> = args.iter().enumerate().filter(|(_, a)| a.name.is_none()).collect();
    match param {
        Param::At(n) => match positional.get(n) {
            Some((at, a)) => Ok(part(of, *at, &a.value)),
            None if args.iter().any(|a| a.name.is_some()) => at_item(
                of,
                format!(
                    "This {} has {} positional argument(s), and without the types it cannot be known which \
                     parameter is {}; supply the types",
                    shown(ctor),
                    positional.len(),
                    n
                ),
            ),
            None => at_item(of, format!("This {} has no argument {}", shown(ctor), n)),
        },
        Param::Named(name) => match args.iter().position(|a| a.name.as_deref() == Some(name)) {
            Some(at) => Ok(part(of, at, &args[at].value)),
            None => at_item(
                of,
                format!(
                    "This {} does not give {} by name, and without the types it cannot be known whether it is \
                     given by position or left to its default; supply the types",
                    shown(ctor),
                    name
                ),
            ),
        },
    }
}

/// The default of a part of a constructor that was left out, whose type is given.
fn default_of(of: &Item, ty: Ty) -> R<Item> {
    let Some(typing) = typing() else {
        return at_item(of, "A default cannot be worked out without the types");
    };
    let default = typing
        .types
        .default_value(&ty, of.value.pos)
        .or_else(|m| at_item(of, m))?;
    Ok(beside(of, &default, Some(ty)))
}

/// A field that a record does not have a member for: its default if it is one that the constructor may leave out, and
/// `None` if there is no such field. Without the types it is an error for a constructor, since the field may have been
/// left out. A bare record has every field that it is declared with.
fn left_out_field(of: &Item, name: &str) -> R<Option<Item>> {
    let ValueKind::Tagged { name: ctor, .. } = &of.value.kind else {
        return Ok(None);
    };
    let Some(typing) = typing() else {
        return at_item(
            of,
            format!(
                "This {} does not give {}, and without the types it cannot be known whether it is left to its \
                 default; supply the types",
                shown(ctor),
                name
            ),
        );
    };
    let optional = typing.types.optional_fields(ctor, of.ty.as_ref());
    match optional.into_iter().find(|(field, _)| field == name) {
        Some((_, ty)) => default_of(of, ty).map(Some),
        None => Ok(None),
    }
}

/// The type of a field of a record, if the types give it.
fn field_type(of: &Item, name: &str) -> Option<Ty> {
    let typing = typing()?;
    let fields = typing.types.record_fields(&of.value, of.ty.as_ref())?;
    fields.into_iter().find(|(n, _)| n == name).map(|(_, ty)| ty)
}

/// The type of the elements of an array, if the types give it.
fn element_type(of: &Item) -> Option<Ty> {
    typing()?.types.element_type(&of.value, of.ty.as_ref())
}

fn field(of: &Item, name: &str) -> R<Item> {
    let of = &deref(of)?;
    let members = match &of.value.kind {
        ValueKind::Record(ms) => ms,
        ValueKind::Tagged {
            body: Some(TaggedBody::Record(ms)),
            ..
        } => ms,
        ValueKind::Tagged {
            name: ctor,
            body: Some(TaggedBody::Tuple(args)),
        } => return argument(of, ctor, args, Param::Named(name)),
        ValueKind::Tagged { name: ctor, body: None } => {
            return at_item(of, format!("{} has no body, so it has no field {}", shown(ctor), name))
        }
        _ => {
            return at_item(
                of,
                format!(
                    "{} has no fields, so it has no field {}",
                    capitalised(&describe_item(of)),
                    name
                ),
            )
        }
    };
    match members.iter().position(|m| m.name == name) {
        Some(at) => Ok(typed_part(of, at, &members[at].value, field_type(of, name))),
        None => match left_out_field(of, name)? {
            Some(default) => Ok(default),
            None => at_item(of, format!("This record has no field {}", name)),
        },
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn position(of: &Item, n: usize) -> R<Item> {
    let of = &deref(of)?;
    let ValueKind::Tagged { name, body } = &of.value.kind else {
        return at_item(
            of,
            format!(
                "{} has no arguments, so it has no argument {}",
                capitalised(&describe_item(of)),
                n
            ),
        );
    };
    let Some(TaggedBody::Tuple(args)) = body else {
        return at_item(of, format!("{} has no tuple, so it has no argument {}", shown(name), n));
    };
    argument(of, name, args, Param::At(n))
}

/// The elements of an array, bare or as a constructor's body.
fn elements(of: &Item) -> Option<&Vec<Value>> {
    match &of.value.kind {
        ValueKind::Array(items) => Some(items),
        ValueKind::Tagged {
            body: Some(TaggedBody::Array(items)),
            ..
        } => Some(items),
        _ => None,
    }
}

fn index_of(index: &Item) -> R<usize> {
    kind_told(index)?;
    // The kind is that of its type, since a whole number that is written in a Float field is a Float.
    match num(index) {
        Some((NumKind::Nat, t)) => t
            .parse::<usize>()
            .or_else(|_| at_item(index, format!("{} is too large to be an index", t))),
        _ => at_item(
            index,
            format!("An index must be a Nat, and this is {}", describe_item(index)),
        ),
    }
}

fn element(of: &Item, index: &Item) -> R<Item> {
    let of = &deref(of)?;
    let Some(items) = elements(of) else {
        return at_item(
            of,
            format!(
                "{} is not an array, so it cannot be indexed",
                capitalised(&describe_item(of))
            ),
        );
    };
    let i = index_of(index)?;
    match items.get(i) {
        Some(v) => Ok(typed_part(of, i, v, element_type(of))),
        None => at_item(
            of,
            format!("The index {} is out of range for an array of {}", i, items.len()),
        ),
    }
}

fn closure_arg<'a>(args: &'a [Expr], at: usize, name: &str, pos: Pos) -> R<&'a Rc<Closure>> {
    match args.get(at).map(|a| &a.kind) {
        Some(ExprKind::Closure(c)) => Ok(c),
        _ => at_query(pos, format!("{} takes a closure", name)),
    }
}

/// Binds an item to a closure's parameter and evaluates the body. `None` if the parameter does not match, which only
/// a refutable pattern can do.
fn apply(closure: &Closure, env: &Env, arg: &Item) -> R<Option<Val>> {
    let param = &closure.params[0];
    match bind(param, arg, env)? {
        None => Ok(None),
        Some(inner) => Ok(Some(eval(&closure.body, &inner, &mut None)?)),
    }
}

/// As `apply`, for a parameter that must always match and a body that must give one value.
fn apply_one(closure: &Closure, env: &Env, arg: &Item) -> R<Item> {
    match apply(closure, env, arg)? {
        Some(Val::One(item)) => Ok(item),
        Some(Val::Many(_)) => at_query(
            closure.body.pos,
            "This is an iterator, which cannot be a value here; use .collect() to make an array of it, or flat_map",
        ),
        None => at_item(arg, "This value does not match the closure's parameter"),
    }
}

fn option(item: &Item) -> R<Option<Item>> {
    let item = &deref(item)?;
    if let ValueKind::Tagged { name, body } = &item.value.kind {
        match (canonical(name), body) {
            ("None", None) => return Ok(None),
            ("Some", Some(TaggedBody::Tuple(args))) if args.len() == 1 && args[0].name.is_none() => {
                // The type of what is in an Option is the argument of its type, when that is known.
                let inner = match &item.ty {
                    Some(Ty::Enum(_, args)) if args.len() == 1 => Some(args[0].clone()),
                    _ => None,
                };
                return Ok(Some(typed_part(item, 0, &args[0].value, inner)));
            }
            _ => {}
        }
    }
    at_item(
        item,
        format!(
            "Expected an Option, Some(..) or None, but found {}",
            describe(&item.value)
        ),
    )
}

/// The stream of an iterator, or of an array's elements, as `flat_map` accepts either.
fn into_stream(val: Val) -> R<Stream> {
    match val {
        Val::Many(stream) => Ok(stream),
        Val::One(of) => match elements(&of) {
            Some(items) => {
                let ty = element_type(&of);
                let items: Vec<Item> = items
                    .iter()
                    .enumerate()
                    .map(|(at, v)| typed_part(&of, at, v, ty.clone()))
                    .collect();
                Ok(Box::new(items.into_iter().map(Ok)))
            }
            None => at_item(
                &of,
                format!("Expected an iterator or an array, but found {}", describe(&of.value)),
            ),
        },
    }
}

fn nat_arg(args: &[Expr], name: &str, pos: Pos, env: &Env, values: &mut Option<Stream>) -> R<usize> {
    let Some(arg) = args.first() else {
        return at_query(pos, format!("{} takes a Nat", name));
    };
    index_of(&item(arg, env, values)?)
}

fn stream_method(
    mut stream: Stream,
    name: &str,
    args: &[Expr],
    pos: Pos,
    env: &Env,
    values: &mut Option<Stream>,
) -> R<Val> {
    let env = env.clone();
    let many = |s: Stream| Ok(Val::Many(s));
    match name {
        "map" => {
            let c = closure_arg(args, 0, name, pos)?.clone();
            many(Box::new(stream.map(move |r| r.and_then(|i| apply_one(&c, &env, &i)))))
        }
        "filter" => {
            let c = closure_arg(args, 0, name, pos)?.clone();
            many(Box::new(stream.filter_map(move |r| {
                match r.and_then(|i| {
                    let keep = as_bool(&apply_one(&c, &env, &i)?)?;
                    Ok(keep.then_some(i))
                }) {
                    Ok(Some(i)) => Some(Ok(i)),
                    Ok(None) => None,
                    Err(e) => Some(Err(e)),
                }
            })))
        }
        "filter_map" => {
            let c = closure_arg(args, 0, name, pos)?.clone();
            many(Box::new(stream.filter_map(
                move |r| match r.and_then(|i| option(&apply_one(&c, &env, &i)?)) {
                    Ok(o) => o.map(Ok),
                    Err(e) => Some(Err(e)),
                },
            )))
        }
        "filter_match" => {
            let c = closure_arg(args, 0, name, pos)?.clone();
            many(Box::new(stream.filter_map(move |r| {
                let result = r.and_then(|i| match apply(&c, &env, &i)? {
                    None => Ok(None),
                    Some(Val::One(item)) => Ok(Some(item)),
                    Some(Val::Many(_)) => at_query(c.body.pos, "This is an iterator, which cannot be a value here"),
                });
                match result {
                    Ok(o) => o.map(Ok),
                    Err(e) => Some(Err(e)),
                }
            })))
        }
        "walk_match" => {
            let c = closure_arg(args, 0, name, pos)?.clone();
            many(Box::new(Walk::new(stream, c, env)))
        }
        "flat_map" => {
            let c = closure_arg(args, 0, name, pos)?.clone();
            let mut current: Option<Stream> = None;
            let mut failed = false;
            many(Box::new(std::iter::from_fn(move || loop {
                if failed {
                    return None;
                }
                if let Some(inner) = current.as_mut() {
                    match inner.next() {
                        Some(r) => return Some(r),
                        None => current = None,
                    }
                }
                let next = match stream.next()? {
                    Ok(i) => i,
                    Err(e) => {
                        failed = true;
                        return Some(Err(e));
                    }
                };
                let result = match apply(&c, &env, &next) {
                    Ok(Some(val)) => into_stream(val),
                    Ok(None) => at_item(&next, "This value does not match the closure's parameter"),
                    Err(e) => Err(e),
                };
                match result {
                    Ok(s) => current = Some(s),
                    Err(e) => {
                        failed = true;
                        return Some(Err(e));
                    }
                }
            })))
        }
        "take" => {
            let n = nat_arg(args, name, pos, &env, values)?;
            many(Box::new(stream.take(n)))
        }
        "skip" => {
            let n = nat_arg(args, name, pos, &env, values)?;
            many(Box::new(Skip { stream, left: n }))
        }
        "next" => match stream.next() {
            Some(r) => Ok(Val::One(some(r?))),
            None => Ok(Val::One(none(pos))),
        },
        "nth" => {
            let n = nat_arg(args, name, pos, &env, values)?;
            for _ in 0..n {
                if stream.next().transpose()?.is_none() {
                    return Ok(Val::One(none(pos)));
                }
            }
            match stream.next() {
                Some(r) => Ok(Val::One(some(r?))),
                None => Ok(Val::One(none(pos))),
            }
        }
        "last" => {
            let mut last = None;
            for r in stream {
                last = Some(r?);
            }
            Ok(Val::One(last.map(some).unwrap_or_else(|| none(pos))))
        }
        "count" => {
            let mut n: u64 = 0;
            for r in stream {
                r?;
                n += 1;
            }
            Ok(Val::One(made(ValueKind::Nat(n.to_string()), pos, &query_src(), false)))
        }
        "collect" => {
            let mut items = Vec::new();
            for r in stream {
                items.push(r?);
            }
            let common = common_kind(&items)?;
            let src = items.first().map(|i| i.src.clone()).unwrap_or_else(query_src);
            // The array keeps the type of its elements, so that it is known again when they are taken out.
            let element = element_of(&items, pos)?;
            let mut adapted = Vec::new();
            for item in items {
                adapted.push(match common {
                    Some(common) => adapt(item, common)?,
                    None => item,
                });
            }
            // The elements can come from several inputs, and each keeps its own.
            let parts = parts_from(&adapted, &src, names_file());
            let values = adapted.into_iter().map(|i| i.value).collect();
            let mut array = made(ValueKind::Array(values), pos, &src, false);
            array.ty = element.map(|t| Ty::Array(Rc::new(t)));
            array.parts = parts;
            Ok(Val::One(array))
        }
        "any" | "all" | "find" => {
            let c = closure_arg(args, 0, name, pos)?.clone();
            for r in stream {
                let i = r?;
                let hit = as_bool(&apply_one(&c, &env, &i)?)?;
                match (name, hit) {
                    ("any", true) => return Ok(Val::One(boolean(true, pos))),
                    ("all", false) => return Ok(Val::One(boolean(false, pos))),
                    ("find", true) => return Ok(Val::One(some(i))),
                    _ => {}
                }
            }
            Ok(Val::One(match name {
                "any" => boolean(false, pos),
                "all" => boolean(true, pos),
                _ => none(pos),
            }))
        }
        _ => at_query(pos, format!("An iterator has no method {}", name)),
    }
}

/// `skip`, which skips lazily, so that an error in a skipped value is still reported.
/// The number of nodes in a value: each value is one, and so is each part of it, however deep.
fn nodes(value: &Value) -> usize {
    1 + match &value.kind {
        ValueKind::Array(items) => items.iter().map(nodes).sum(),
        ValueKind::Record(members) => members.iter().map(|m| nodes(&m.value)).sum(),
        ValueKind::Tagged { body, .. } => match body {
            None => 0,
            Some(TaggedBody::Record(members)) => members.iter().map(|m| nodes(&m.value)).sum(),
            Some(TaggedBody::Tuple(args)) => args.iter().map(|a| nodes(&a.value)).sum(),
            Some(TaggedBody::Array(items)) => items.iter().map(nodes).sum(),
        },
        _ => 0,
    }
}

/// The number of nodes in a value that a typed query reads, which counts the default of an argument or a field that is
/// left out of a constructor, and the value of a const in place of its name, since the query finds them as it finds
/// what is written. Untyped, or where a type is not known, it is the count of the nodes that are written.
fn typed_nodes(value: &Value, ty: Option<&Ty>) -> usize {
    let Some(typing) = typing() else { return nodes(value) };
    if let ValueKind::Tagged { name, body: None } = &value.kind {
        if let Some(count) = const_nodes(&typing, name) {
            return count;
        }
    }
    // The fields are looked up by name, since the members may be written in any order, and through an index, since
    // searching the fields for each member would make the count quadratic in the width of a record.
    let of_members = |members: &[Member], fields: &[(String, Ty)]| -> usize {
        let by_name: HashMap<&str, &Ty> = fields
            .iter()
            .filter(|(_, t)| known(t))
            .map(|(n, t)| (n.as_str(), t))
            .collect();
        members
            .iter()
            .map(|m| typed_nodes(&m.value, by_name.get(m.name.as_str()).copied()))
            .fold(0, usize::saturating_add)
    };
    let of_items = |items: &[Value], element: Option<Ty>| -> usize {
        items
            .iter()
            .map(|v| typed_nodes(v, element.as_ref()))
            .fold(0, usize::saturating_add)
    };
    // The count saturates, since a const that refers to others can stand for a tree too large to count.
    1usize.saturating_add(match &value.kind {
        ValueKind::Array(items) => of_items(items, typing.types.element_type(value, ty).filter(known)),
        ValueKind::Record(members) => of_members(members, &typing.types.record_fields(value, ty).unwrap_or_default()),
        ValueKind::Tagged { name, body } => match body {
            None => 0,
            Some(TaggedBody::Record(members)) => {
                let given: HashSet<&str> = members.iter().map(|m| m.name.as_str()).collect();
                let left_out = typing.types.optional_fields(name, ty).into_iter();
                left_out
                    .filter(|(field, _)| !given.contains(field.as_str()))
                    // A default that cannot be made counts as nothing, since finding the field reports it.
                    .map(|(_, ty)| typing.types.default_value(&ty, value.pos).map_or(0, |d| nodes(&d)))
                    .fold(
                        of_members(members, &typing.types.record_fields(value, ty).unwrap_or_default()),
                        usize::saturating_add,
                    )
            }
            Some(TaggedBody::Array(items)) => of_items(items, typing.types.ctor_element(name, ty).filter(known)),
            Some(TaggedBody::Tuple(args)) => {
                let bound = typing.types.tuple_params(name, ty).and_then(|(params, tys)| {
                    Some((bind_arguments(value.pos, name, &params, args).ok()?.0, params, tys))
                });
                match bound {
                    Some((targets, params, tys)) => {
                        // The argument that each parameter is given, if any, found once rather than by a search for
                        // each parameter, which would make the count quadratic in the number of arguments.
                        let mut given: Vec<Option<usize>> = vec![None; params.len()];
                        for (at, &target) in targets.iter().enumerate() {
                            // A target is the index of a parameter that the argument was bound to, so it is in
                            // range; the check keeps a count from panicking if that were ever not so.
                            if let Some(slot) = given.get_mut(target) {
                                *slot = Some(at);
                            }
                        }
                        (0..params.len())
                            .map(|i| match given[i] {
                                Some(at) => typed_nodes(&args[at].value, Some(&tys[i]).filter(|t| known(t))),
                                // A default that cannot be made counts as nothing, since finding the argument
                                // reports it.
                                None => typing.types.default_value(&tys[i], value.pos).map_or(0, |d| nodes(&d)),
                            })
                            .fold(0, usize::saturating_add)
                    }
                    None => args.iter().map(|a| nodes(&a.value)).sum(),
                }
            }
        },
        _ => 0,
    })
}

/// The nodes of the value of a const, counted with its declared type, as `deref` gives it to the query: none if the
/// name is not a const. The name stands for the value and is not a node of its own. Each const is counted once, since
/// a chain of consts that refer to others, each used twice, would otherwise cost a pass for every use. A const cannot
/// refer to itself, so the counting ends.
fn const_nodes(typing: &Typing, name: &str) -> Option<usize> {
    if !crate::query::is_const_name(name) || matches!(canonical(name), "true" | "false" | "None") {
        return None;
    }
    if let Some(&count) = typing.const_nodes.borrow().get(name) {
        return Some(count);
    }
    let (value, ty) = typing.types.constant(name)?;
    // The borrow is not held across the count, which may count the consts that this one refers to.
    let count = typed_nodes(value, ty.as_ref().filter(|t| known(t)));
    typing.const_nodes.borrow_mut().insert(name.to_string(), count);
    Some(count)
}

/// The values of `walk_match`: each value of the input, then everything that the closure finds under it, before the
/// next value of the input. A node is followed by its children in the order that the closure gives them, so the order
/// is pre-order and depth first. The children of a node are found when the walk asks for the one after it, so that
/// `take` and `find` do not run the closure early.
struct Walk {
    roots: Stream,
    closure: Rc<Closure>,
    env: Env,
    /// The children still to be visited, of the nodes on the way down from the value that the walk started from, each
    /// with its number of nodes; the innermost is last.
    stack: Vec<std::vec::IntoIter<(Item, usize)>>,
    /// The nodes of all the children on the stack, which the walk holds while it waits to visit them.
    waiting: usize,
    /// The node that has been given out, whose children have not been looked for.
    expand: Option<Item>,
    /// Where the walk started, for the message of an error, and how much it may visit.
    root_src: Rc<str>,
    root_pos: Pos,
    root_nodes: usize,
    budget: usize,
    visited: usize,
    failed: bool,
}

impl Walk {
    fn new(roots: Stream, closure: Rc<Closure>, env: Env) -> Walk {
        Walk {
            roots,
            closure,
            env,
            stack: Vec::new(),
            waiting: 0,
            expand: None,
            root_src: query_src(),
            root_pos: Pos { line: 1, col: 1 },
            root_nodes: 0,
            budget: 0,
            visited: 0,
            failed: false,
        }
    }

    /// The error of a walk that has passed a limit, at the value that it started from.
    fn too_much(&self, what: &str, unit: &str, limit: usize) -> Failure {
        Failure::Error(Diagnostic::new(
            &self.root_src,
            self.root_pos,
            format!(
                "{} more than {} {}, which is {} times the {} nodes of the value that it started from; raise \
                 --walk-factor if the closure builds new values",
                what,
                limit,
                unit,
                walk_factor(),
                self.root_nodes
            ),
        ))
    }

    /// The children of a node, each with its number of nodes, and the nodes that will then wait: no children if the
    /// node does not match the closure's parameter. The nodes of all the children that wait on the stack, these
    /// included, may not be more than the walk may visit. The visits alone do not bound the memory of a walk: one whose
    /// closure builds values, such as `|n| [{ a: n, b: n }]`, doubles a value at each step, and `|n| [n, n]` leaves a
    /// full copy waiting at every level that it goes down. A closure that only picks out distinct parts of its node can
    /// never pass the limit, since what waits is then separate parts of the input. All the children that the closure
    /// gives are counted before any of them is yielded, so a later child that is too large, or that fails, stops the
    /// walk before an earlier valid one is yielded.
    fn children(&self, node: &Item) -> R<(Vec<(Item, usize)>, usize)> {
        let children: Vec<Item> = match apply(&self.closure, &self.env, node)? {
            None => return Ok((Vec::new(), self.waiting)),
            Some(val) => into_stream(val)?.collect::<R<_>>()?,
        };
        let mut waiting = self.waiting;
        let mut sized = Vec::with_capacity(children.len());
        for child in children {
            let nodes = typed_nodes(&child.value, child.ty.as_ref());
            waiting = waiting.saturating_add(nodes);
            if waiting > self.budget {
                return Err(self.too_much("This walk holds", "nodes waiting to be visited", self.budget));
            }
            sized.push((child, nodes));
        }
        Ok((sized, waiting))
    }

    fn step(&mut self) -> Option<R<Item>> {
        if let Some(node) = self.expand.take() {
            match self.children(&node) {
                Ok((children, waiting)) => {
                    self.waiting = waiting;
                    self.stack.push(children.into_iter());
                }
                Err(e) => return Some(Err(e)),
            }
        }
        // The next node under the value that the walk started from, or else the next value of the input.
        let next = loop {
            match self.stack.last_mut() {
                Some(top) => match top.next() {
                    Some((item, nodes)) => {
                        // The total saturates, since a const can stand for a tree too large to count, so it may be
                        // less than the children that it was made from.
                        self.waiting = self.waiting.saturating_sub(nodes);
                        break item;
                    }
                    None => {
                        self.stack.pop();
                    }
                },
                None => {
                    let root = match self.roots.next()? {
                        Ok(root) => root,
                        Err(e) => return Some(Err(e)),
                    };
                    self.root_src = root.src.clone();
                    self.root_pos = root.value.pos;
                    self.root_nodes = typed_nodes(&root.value, root.ty.as_ref());
                    self.budget = self.root_nodes.saturating_mul(walk_factor());
                    self.visited = 0;
                    break root;
                }
            }
        };
        self.visited += 1;
        if self.visited > self.budget {
            return Some(Err(self.too_much("This walk visited", "values", self.budget)));
        }
        self.expand = Some(next.clone());
        Some(Ok(next))
    }
}

impl Iterator for Walk {
    type Item = R<Item>;

    fn next(&mut self) -> Option<R<Item>> {
        if self.failed {
            return None;
        }
        let result = self.step();
        // An error ends the walk, as it ends a `flat_map`, since the place to carry on from is not known.
        self.failed = matches!(result, Some(Err(_)));
        result
    }
}

struct Skip {
    stream: Stream,
    left: usize,
}

impl Iterator for Skip {
    type Item = Result<Item, Failure>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.left > 0 {
            self.left -= 1;
            if let Err(e) = self.stream.next()? {
                return Some(Err(e));
            }
        }
        self.stream.next()
    }
}

fn string(item: &Item) -> Option<&str> {
    match &item.value.kind {
        ValueKind::Str(s) => Some(s),
        _ => None,
    }
}

fn value_method(of: Item, name: &str, args: &[Expr], pos: Pos, env: &Env, values: &mut Option<Stream>) -> R<Val> {
    let one = |i: Item| Ok(Val::One(i));
    let nat = |n: usize| made(ValueKind::Nat(n.to_string()), pos, &query_src(), false);
    let str_value = |s: String| made(ValueKind::Str(s), pos, &query_src(), false);
    let str_arg = |values: &mut Option<Stream>| -> R<String> {
        let Some(arg) = args.first() else {
            return at_query(pos, format!("{} takes a String", name));
        };
        let a = item(arg, env, values)?;
        match string(&a) {
            Some(s) => Ok(s.to_string()),
            None => at_item(
                &a,
                format!("{} takes a String, and this is {}", name, describe(&a.value)),
            ),
        }
    };
    if name == "update" {
        let c = closure_arg(args, 0, name, pos)?;
        return one(update(c, env, of)?);
    }
    let of = deref(&of)?;
    if let Some(ty) = TemporalType::of(&of.value.kind) {
        return temporal_method(ty, &of, name, args, pos, env, values).map(Val::One);
    }
    if let Some(text) = string(&of) {
        let text = text.to_string();
        return match name {
            "len" => at_query(pos, super::check::STRING_LEN),
            "char_count" => one(nat(text.chars().count())),
            "byte_len" => one(nat(text.len())),
            "is_empty" => one(boolean(text.is_empty(), pos)),
            "contains" => one(boolean(text.contains(str_arg(values)?.as_str()), pos)),
            "starts_with" => one(boolean(text.starts_with(str_arg(values)?.as_str()), pos)),
            "ends_with" => one(boolean(text.ends_with(str_arg(values)?.as_str()), pos)),
            "trim" => one(str_value(text.trim().to_string())),
            "to_lowercase" => one(str_value(text.to_lowercase())),
            "to_uppercase" => one(str_value(text.to_uppercase())),
            "char_strings" => {
                let src = query_src();
                let items: Vec<R<Item>> = text
                    .chars()
                    .map(|c| Ok(made(ValueKind::Str(c.to_string()), pos, &src, false)))
                    .collect();
                Ok(Val::Many(Box::new(items.into_iter())))
            }
            "split" => {
                let sep = str_arg(values)?;
                let src = query_src();
                let items: Vec<R<Item>> = text
                    .split(sep.as_str())
                    .map(|s| Ok(made(ValueKind::Str(s.to_string()), pos, &src, false)))
                    .collect();
                Ok(Val::Many(Box::new(items.into_iter())))
            }
            "chars" => at_query(
                pos,
                "Constructo has no character type yet; use char_strings(), which gives strings",
            ),
            _ => at_query(pos, format!("A String has no method {}", name)),
        };
    }
    if let Some(items) = elements(&of) {
        return match name {
            "len" => one(nat(items.len())),
            "is_empty" => one(boolean(items.is_empty(), pos)),
            "contains" => {
                let Some(arg) = args.first() else {
                    return at_query(pos, "contains takes a value");
                };
                let x = deref(&item(arg, env, values)?)?;
                one(boolean(in_array(&x, &of)?, pos))
            }
            "first" => one(items
                .first()
                .map(|v| some(typed_part(&of, 0, v, element_type(&of))))
                .unwrap_or_else(|| none(pos))),
            "last" => one(items
                .last()
                .map(|v| some(typed_part(&of, items.len() - 1, v, element_type(&of))))
                .unwrap_or_else(|| none(pos))),
            "get" => {
                let i = nat_arg(args, name, pos, env, values)?;
                one(items
                    .get(i)
                    .map(|v| some(typed_part(&of, i, v, element_type(&of))))
                    .unwrap_or_else(|| none(pos)))
            }
            "iter" => {
                let ty = element_type(&of);
                let items: Vec<R<Item>> = items
                    .iter()
                    .enumerate()
                    .map(|(at, v)| Ok(typed_part(&of, at, v, ty.clone())))
                    .collect();
                Ok(Val::Many(Box::new(items.into_iter())))
            }
            _ => at_query(pos, format!("An array has no method {}", name)),
        };
    }
    if let ValueKind::Tagged { name: ctor, .. } = &of.value.kind {
        if matches!(canonical(ctor), "Some" | "None") {
            let inner = option(&of)?;
            return match name {
                "is_some" => one(boolean(inner.is_some(), pos)),
                "is_none" => one(boolean(inner.is_none(), pos)),
                "unwrap_or" => match inner {
                    Some(i) => one(i),
                    None => match args.first() {
                        Some(a) => one(item(a, env, values)?),
                        None => at_query(pos, "unwrap_or takes a value"),
                    },
                },
                _ => at_query(pos, format!("An Option has no method {}", name)),
            };
        }
    }
    at_item(
        &of,
        format!("{} has no method {}", capitalised(&describe(&of.value)), name),
    )
}

/// A method of a date or time.
fn temporal_method(
    ty: TemporalType,
    of: &Item,
    name: &str,
    args: &[Expr],
    pos: Pos,
    env: &Env,
    values: &mut Option<Stream>,
) -> R<Item> {
    let built = |kind| made(kind, pos, &query_src(), false);
    let Some(method) = temporal::method(name).filter(|_| temporal::has(ty, name)) else {
        return at_item(
            of,
            format!("{} has no method {}", capitalised(&describe(&of.value)), name),
        );
    };
    // The checks before the query runs have counted the arguments, so these are defensive checks.
    let mut argument = || match args.first() {
        Some(arg) => deref(&item(arg, env, values)?),
        None => at_query(pos, format!("{} takes a value", name)),
    };
    // A value that does not have a part, or a sum, is left to the errors below, although `has` has ruled it out.
    let missing = || format!("{} has no method {}", capitalised(&describe(&of.value)), name);
    match method {
        temporal::Method::Part | temporal::Method::Offset | temporal::Method::Half(_) => {
            match temporal::part(&of.value.kind, name) {
                Some(kind) => Ok(built(kind)),
                None => at_item(of, missing()),
            }
        }
        temporal::Method::Add => {
            let count = argument()?;
            kind_told(&count)?;
            let number = match num(&count) {
                Some((NumKind::Nat | NumKind::Int, text)) => text.parse::<i64>().ok(),
                _ => {
                    return at_item(
                        &count,
                        format!("{} takes an Int or a Nat, and this is {}", name, describe_item(&count)),
                    )
                }
            };
            match number.and_then(|number| temporal::add(&of.value.kind, name, number)) {
                Some(kind) => Ok(built(kind)),
                None => at_item(of, format!("The result of {} is outside the years 0000 to 9999", name)),
            }
        }
        temporal::Method::Since => {
            let other = argument()?;
            match temporal::since(&of.value.kind, &other.value.kind) {
                Some(difference) => Ok(built(crate::codec::int(difference).kind)),
                None => at_item(
                    &other,
                    format!(
                        "{} takes {}, and this is {}",
                        name,
                        describe(&of.value),
                        describe(&other.value)
                    ),
                ),
            }
        }
    }
}

/// One step of the path that an assignment changes.
enum Step {
    Field(String),
    Position(usize),
    Index(usize),
}

/// `value.update(|v| v.path op= new)`: a copy of the value with the place at the path changed.
fn update(closure: &Closure, env: &Env, of: Item) -> R<Item> {
    let ExprKind::Assign { target, op, value } = &closure.body.kind else {
        return at_query(
            closure.body.pos,
            "The closure of update must assign to a path, as in |v| v.x = 1",
        );
    };
    let Some(inner) = bind(&closure.params[0], &of, env)? else {
        return at_item(&of, "This value does not match the closure's parameter");
    };
    // The path is read from the target, innermost step last, down to the parameter's name.
    let mut steps = Vec::new();
    let mut at = &**target;
    loop {
        match &at.kind {
            ExprKind::Field(next, name) => {
                steps.push(Step::Field(name.clone()));
                at = next;
            }
            ExprKind::Position(next, n) => {
                steps.push(Step::Position(*n));
                at = next;
            }
            ExprKind::Index(next, index) => {
                steps.push(Step::Index(index_of(&item(index, &inner, &mut None)?)?));
                at = next;
            }
            ExprKind::Var(_) => break,
            _ => {
                return at_query(
                    at.pos,
                    "An assignment changes a path from the closure's parameter, as in v.a.b[0]",
                )
            }
        }
    }
    steps.reverse();
    let new = item(value, &inner, &mut None)?;
    let new = match op {
        None => new,
        Some(op) => {
            let Val::One(current) = eval(target, &inner, &mut None)? else {
                return at_query(target.pos, "The target of an assignment must be one value");
            };
            arithmetic(*op, &current, &new, closure.body.pos)?
        }
    };
    let mut result = of.clone();
    let changed = set_path(
        &mut result.value,
        of.ty.clone(),
        origin(&of),
        &steps,
        &new,
        closure.body.pos,
    )?;
    result.src = changed.origin.src;
    result.file = changed.origin.file;
    result.parts = changed.origin.parts;
    result.ty = changed.ty.as_ref().map(unmarked);
    result.lit = false;
    Ok(result)
}

/// What an assignment makes of the value of a place on its path.
struct Changed {
    /// Where the value now comes from.
    origin: Origin,
    /// The type that the value now has, if it is known. The new value settles what its place left open, as the `T` of
    /// a `None` that is replaced. What is not known of the values that were not changed is marked as `untouched`.
    ty: Option<Ty>,
}

/// Puts the new value at the end of the path from `at`, which came from `origin`, and gives what `at` then is: the new
/// value may come from somewhere else than the part that it replaces.
fn set_path(at: &mut Value, ty: Option<Ty>, origin: Origin, steps: &[Step], new: &Item, pos: Pos) -> R<Changed> {
    let ty = ty.and_then(|ty| type_found(ty, at));
    let here = Item {
        value: at.clone(),
        src: origin.src,
        lit: false,
        ty: ty.clone(),
        file: origin.file,
        parts: origin.parts,
    };
    let Some((step, rest)) = steps.split_first() else {
        let found = type_of(new);
        if let Some(ty) = &ty {
            if !item_fits(new, ty) {
                return at_query(
                    pos,
                    format!(
                        "The new value is {}, which does not fit where it goes, which is of type {}",
                        describe_unfit(new, ty),
                        ty_text(ty)
                    ),
                );
            }
        }
        if typing().is_some_and(|t| t.must_tell) && ty.as_ref().is_some_and(|ty| in_doubt(&found, ty)) {
            return at_query(pos, cannot_tell("the new value fits where it goes"));
        }
        *at = new.value.clone();
        return Ok(Changed {
            origin: self::origin(new),
            ty: Some(ty.map_or_else(|| found.clone(), |ty| settled(&untouched(&ty), &found))),
        });
    };
    // A const is changed by changing a copy of its value, so the reference is replaced by the value.
    let here = deref(&here)?;
    *at = here.value.clone();
    let child_ty: Option<Ty>;
    let index: usize;
    let slot: &mut Value = match (step, &mut at.kind) {
        (Step::Field(name), ValueKind::Record(ms))
        | (
            Step::Field(name),
            ValueKind::Tagged {
                body: Some(TaggedBody::Record(ms)),
                ..
            },
        ) => {
            child_ty = field_type(&here, name);
            match ms.iter().position(|m| &m.name == name) {
                Some(at) => {
                    index = at;
                    &mut ms[at].value
                }
                None => {
                    // An optional field that was left out is given, with the value of its default.
                    let Some(default) = left_out_field(&here, name)? else {
                        return at_item(&here, format!("This record has no field {}", name));
                    };
                    ms.push(Member {
                        name: name.clone(),
                        pos: here.value.pos,
                        value: default.value,
                    });
                    index = ms.len() - 1;
                    &mut ms[index].value
                }
            }
        }
        (
            Step::Field(_) | Step::Position(_),
            ValueKind::Tagged {
                name: ctor,
                body: Some(TaggedBody::Tuple(args)),
            },
        ) => {
            let param = match step {
                Step::Field(name) => Param::Named(name),
                Step::Position(n) => Param::At(*n),
                Step::Index(_) => unreachable!("matched above"),
            };
            // Finding the argument reports a parameter that is missing, or one that cannot be found without the
            // types, and gives the type of the parameter.
            let found = argument(&here, ctor, args, param)?;
            child_ty = found.ty.clone();
            match tuple_slot(&here, ctor, args, param) {
                Some(at) => {
                    index = at;
                    &mut args[at].value
                }
                None => {
                    // A named parameter that was left out is given, by name, with the value of its default.
                    let Some(name) = param_name(&here, ctor, param) else {
                        return at_item(&here, "This argument cannot be changed");
                    };
                    args.push(Argument {
                        name: Some(name),
                        pos: here.value.pos,
                        value: found.value,
                    });
                    index = args.len() - 1;
                    &mut args[index].value
                }
            }
        }
        (Step::Index(i), ValueKind::Array(items))
        | (
            Step::Index(i),
            ValueKind::Tagged {
                body: Some(TaggedBody::Array(items)),
                ..
            },
        ) => {
            child_ty = element_type(&here);
            let len = items.len();
            index = *i;
            match items.get_mut(*i) {
                Some(v) => v,
                None => {
                    return at_item(
                        &here,
                        format!("The index {} is out of range for an array of {}", i, len),
                    )
                }
            }
        }
        (Step::Field(name), _) => {
            return at_item(
                &here,
                format!("{} has no field {}", capitalised(&describe_item(&here)), name),
            )
        }
        (Step::Position(n), _) => {
            return at_item(
                &here,
                format!("{} has no argument {}", capitalised(&describe_item(&here)), n),
            )
        }
        (Step::Index(_), _) => {
            return at_item(
                &here,
                format!(
                    "{} is not an array, so it cannot be indexed",
                    capitalised(&describe_item(&here))
                ),
            )
        }
    };
    let changed = set_path(slot, child_ty, origin_of_part(&here, index), rest, new, pos)?;
    let ty = type_with(&here, step, &changed, pos)?;
    // The part that changed is recorded with its new origin, among the origins of the other parts.
    let mut origins: Vec<Option<Origin>> = here.parts.as_deref().cloned().unwrap_or_default();
    if origins.len() <= index {
        origins.resize(index + 1, None);
    }
    origins[index] = relative(changed.origin, &here.src, here.file);
    Ok(Changed {
        origin: Origin {
            src: here.src,
            file: here.file,
            parts: parts_of(origins),
        },
        ty,
    })
}

/// The type of a value from `of` when the part at the step has been changed. It is an error if the new value may
/// disagree with another part that has the same type.
fn type_with(of: &Item, step: &Step, part: &Changed, pos: Pos) -> R<Option<Ty>> {
    let unchanged = || Ok(of.ty.clone());
    let (Some(typing), Some(now)) = (typing(), &part.ty) else {
        return unchanged();
    };
    let decided = |ty: Ty, undecided: bool| {
        if undecided && typing.must_tell {
            return at_query(pos, cannot_tell("the new value agrees with the values beside it"));
        }
        Ok(Some(ty))
    };
    let before = untouched(&type_of(of));
    match (&of.value.kind, &before, step) {
        (ValueKind::Array(items), Ty::Array(element), _) => {
            let mut common = Agreement::default();
            // The other elements keep the type that they had, if there are any.
            let others = (items.len() > 1).then_some(&**element);
            for ty in others.into_iter().chain([now]) {
                if common.add(ty).is_err() {
                    let (this, other) = (describe_type(ty), describe_type(common.seen()));
                    return at_query(pos, unlike_elements(&this, &other));
                }
            }
            let undecided = common.undecided();
            decided(Ty::Array(Rc::new(common.finish())), undecided)
        }
        (ValueKind::Record(_), Ty::Record(fields), Step::Field(changed)) => {
            let field = |(name, ty): &(String, Ty)| (name.clone(), if name == changed { now } else { ty }.clone());
            Ok(Some(Ty::Record(Rc::new(fields.iter().map(field).collect()))))
        }
        (ValueKind::Tagged { name, .. }, _, _) => {
            let Some((_, variant)) = typing.types.ctor(name) else {
                return unchanged();
            };
            // The place of the part among those that the constructor is declared with.
            let (place, called) = match (step, &variant.body) {
                (Step::Field(name), VariantBody::Record(fields)) => {
                    (fields.iter().position(|f| f.name == *name), Part::Field(name))
                }
                (Step::Field(name), VariantBody::Tuple(params)) => {
                    let place = params.iter().position(|p| p.name.as_ref() == Some(name));
                    (place, Part::Argument(Some(name), place.unwrap_or(0)))
                }
                (Step::Position(n), VariantBody::Tuple(params)) => {
                    let name = params.get(*n).and_then(|p| p.name.as_deref());
                    (Some(*n), Part::Argument(name, *n))
                }
                (Step::Index(_), VariantBody::Array(_)) => (Some(0), Part::Element),
                _ => return unchanged(),
            };
            let Some(place) = place else { return unchanged() };
            let beside = |at: usize| match (&of.value.kind, &variant.body) {
                (ValueKind::Tagged { body: Some(body), .. }, declared) => match (body, declared) {
                    (TaggedBody::Array(items), _) => items.len() > 1,
                    (TaggedBody::Record(members), VariantBody::Record(fields)) => {
                        at != place && members.iter().any(|m| m.name == fields[at].name)
                    }
                    (TaggedBody::Tuple(args), _) => at != place && tuple_slot(of, name, args, Param::At(at)).is_some(),
                    _ => false,
                },
                _ => false,
            };
            // The new value fits its place, but the place may be a part that uses an open type parameter twice.
            match typing.types.with_part(name, place, &before, now, beside) {
                Ok(Some((ty, undecided))) => decided(ty, undecided),
                Ok(None) => unchanged(),
                Err(wanted) => at_query(pos, does_not_fit(shown(name), called, &describe_type(now), &wanted)),
            }
        }
        _ => unchanged(),
    }
}

/// The index of the argument that is for a parameter, if one was given.
fn tuple_slot(of: &Item, ctor: &str, args: &[Argument], param: Param) -> Option<usize> {
    if let Some(typing) = typing() {
        if let Some((params, _)) = typing.types.tuple_params(ctor, of.ty.as_ref()) {
            let index = match param {
                Param::At(n) => n,
                Param::Named(name) => params.iter().position(|p| p.name.as_deref() == Some(name))?,
            };
            let (targets, _) = bind_arguments(of.value.pos, ctor, &params, args).ok()?;
            return targets.iter().position(|t| *t == index);
        }
    }
    match param {
        Param::At(n) => args
            .iter()
            .enumerate()
            .filter(|(_, a)| a.name.is_none())
            .nth(n)
            .map(|(i, _)| i),
        Param::Named(name) => args.iter().position(|a| a.name.as_deref() == Some(name)),
    }
}

/// The name of a parameter, which an argument that is added must be given by.
fn param_name(of: &Item, ctor: &str, param: Param) -> Option<String> {
    match param {
        Param::Named(name) => Some(name.to_string()),
        Param::At(n) => typing()?
            .types
            .tuple_params(ctor, of.ty.as_ref())?
            .0
            .get(n)?
            .name
            .clone(),
    }
}

/// Whether an item fits where a type is expected. Its type decides as well as its value, since a Float such as
/// `const h: Float = 5` has the text of a Nat, which would fit a Nat.
fn item_fits(item: &Item, ty: &Ty) -> bool {
    let declared = item.ty.as_ref().filter(|t| known(t));
    fits(ty, &item.value) && declared.is_none_or(|d| super::types::compatible(d, ty))
}

/// Refuses a part of a constructor that the query builds, if it does not fit the type that it is declared with. The
/// check of the query has done this wherever it knew the type of the part, and the rest are known only now.
fn part_fits(ctor: &str, part: Part, given: &Item, ty: &Ty, pos: Pos) -> R<()> {
    if !item_fits(given, ty) {
        return at_query(pos, does_not_fit(shown(ctor), part, &describe_item(given), ty));
    }
    if typing().is_some_and(|t| t.must_tell) && in_doubt_as_part(&type_of(given), ty) {
        return at_query(pos, cannot_tell(&format!("a part of {} fits its type", shown(ctor))));
    }
    Ok(())
}

/// Takes in what a part of a constructor says of its type arguments, and refuses the part if it disagrees with an
/// earlier one.
fn agrees(
    arguments: &mut Option<TypeArguments>,
    ctor: &str,
    part: Part,
    found: &Ty,
    declared: &Type,
    pos: Pos,
) -> R<()> {
    match arguments.as_mut().map_or(Ok(()), |a| a.add(declared, Some(found))) {
        Ok(()) => Ok(()),
        Err(wanted) => at_query(pos, does_not_fit(shown(ctor), part, &describe_type(found), &wanted)),
    }
}

/// Whether a value fits where a type is expected, as far as its kind can tell, with the widening of numbers.
fn fits(ty: &Ty, value: &Value) -> bool {
    if !known(ty) {
        return true;
    }
    match (ty, &value.kind) {
        (Ty::Nat, ValueKind::Nat(_)) => true,
        (Ty::Int, ValueKind::Int(_) | ValueKind::Nat(_)) => true,
        (Ty::Float, ValueKind::Float(_) | ValueKind::Int(_) | ValueKind::Nat(_)) => true,
        (Ty::Str, ValueKind::Str(_)) => true,
        // Only a match decides here, since a const of the type is a name, which is looked up below.
        (Ty::Temporal(temporal), kind) if TemporalType::of(kind) == Some(*temporal) => true,
        (Ty::Regex, ValueKind::Regex(_)) => true,
        (Ty::Array(element), ValueKind::Array(items)) => items.iter().all(|item| fits(element, item)),
        (Ty::Record(fields), ValueKind::Record(members)) => {
            members.len() == fields.len()
                && members
                    .iter()
                    .all(|m| fields.iter().any(|(name, t)| *name == m.name && fits(t, &m.value)))
        }
        (Ty::Enum(name, args), ValueKind::Tagged { name: ctor, body }) => {
            // Only the types of the prelude take its values, and not a type of the same name that a types file declares.
            match (name.as_str(), canonical(ctor), body) {
                (PRELUDE_BOOL, "true" | "false", None) | (PRELUDE_OPTION, "None", None) => return true,
                (PRELUDE_OPTION, "Some", Some(TaggedBody::Tuple(items))) if items.len() == 1 && args.len() == 1 => {
                    return fits(&args[0], &items[0].value)
                }
                _ => {}
            }
            let Some(typing) = typing() else { return true };
            let Some((decl, _)) = typing.types.ctor(ctor) else {
                // A const fits when the value that it names does; a const of some other type does not.
                return const_fits(ty, ctor);
            };
            if decl.name != *name {
                return false;
            }
            fits_body(&typing.types, ctor, ty, value, body.as_ref())
        }
        // A const of a type that is not an enum, such as a Nat, fits by its value as well.
        (_, ValueKind::Tagged { name, body: None }) => const_fits(ty, name),
        _ => false,
    }
}

/// Whether the const of the name, if it is one that the types declare, fits the type. The chain of consts that one
/// value may name ends, since a const cannot refer to itself.
fn const_fits(ty: &Ty, name: &str) -> bool {
    if !crate::query::is_const_name(name) {
        return false;
    }
    let Some(typing) = typing() else { return false };
    let Some((value, declared)) = typing.types.constant(name) else {
        return false;
    };
    // The type of the const decides, as it does for a value of that type: `const h: Float = 5` is a Float, which
    // does not fit a Nat, though its value would. Only without a known type does the value decide.
    match declared {
        Some(declared) if known(declared) => super::types::compatible(declared, ty),
        _ => fits(ty, value),
    }
}

/// Whether the body of a constructor fits the declaration of the constructor, in the enum type that is expected.
fn fits_body(types: &super::types::Types, ctor: &str, ty: &Ty, value: &Value, body: Option<&TaggedBody>) -> bool {
    match body {
        None => matches!(types.ctor(ctor), Some((_, v)) if matches!(v.body, crate::ast::VariantBody::Unit)),
        Some(TaggedBody::Record(members)) => match types.ctor_fields(ctor, Some(ty)) {
            Some(fields) => {
                let optional = types.optional_fields(ctor, Some(ty));
                let given = |name: &str| members.iter().any(|m| m.name == name);
                members
                    .iter()
                    .all(|m| fields.iter().any(|(name, t)| *name == m.name && fits(t, &m.value)))
                    && fields
                        .iter()
                        .all(|(name, _)| given(name) || optional.iter().any(|(left_out, _)| left_out == name))
            }
            None => false,
        },
        Some(TaggedBody::Array(items)) => match types.ctor_element(ctor, Some(ty)) {
            Some(element) => items.iter().all(|item| fits(&element, item)),
            None => false,
        },
        Some(TaggedBody::Tuple(args)) => match types.tuple_params(ctor, Some(ty)) {
            Some((params, tys)) => match bind_arguments(value.pos, ctor, &params, args) {
                Ok((targets, _)) => args.iter().zip(&targets).all(|(a, t)| fits(&tys[*t], &a.value)),
                Err(_) => false,
            },
            None => false,
        },
    }
}

/// A type as a message shows it.
fn ty_text(ty: &Ty) -> String {
    super::types::type_name(ty)
}

fn arithmetic(op: BinOp, a: &Item, b: &Item, pos: Pos) -> R<Item> {
    let (a, b) = (&deref(a)?, &deref(b)?);
    if op == BinOp::Add {
        if let (Some(x), Some(y)) = (string(a), string(b)) {
            return Ok(made(
                ValueKind::Str(format!("{}{}", x, y)),
                pos,
                &query_src(),
                a.lit && b.lit,
            ));
        }
    }
    for operand in [a, b] {
        if number(operand).is_none() {
            return at_item(
                operand,
                format!(
                    "{} needs numbers, or strings for +, and this is {}",
                    op.symbol(),
                    describe(&operand.value)
                ),
            );
        }
    }
    let (kind, x, y) = unify(a, b, "combined with")?;
    let blamed = if a.lit && !b.lit { b } else { a };
    let text = number::arithmetic(op, kind, &x, &y).map_err(|m| {
        // An operand that is too large for an `f64` is an error at itself. Any other is an error of the two together.
        let too_large = |text: &str| kind == NumKind::Float && number::to_f64(text).is_err();
        let at = match (too_large(&x), too_large(&y)) {
            (true, _) => a,
            (_, true) => b,
            _ => blamed,
        };
        num_error(at)(m)
    })?;
    Ok(num_value(text, blamed.value.pos, &blamed.src, a.lit && b.lit))
}

fn binary(op: BinOp, left: &Expr, right: &Expr, pos: Pos, env: &Env, values: &mut Option<Stream>) -> R<Val> {
    let a = item(left, env, values)?;
    match op {
        BinOp::And | BinOp::Or => {
            let first = as_bool(&a)?;
            if (op == BinOp::And && !first) || (op == BinOp::Or && first) {
                return Ok(Val::One(boolean(first, pos)));
            }
            let second = as_bool(&item(right, env, values)?)?;
            return Ok(Val::One(boolean(second, pos)));
        }
        BinOp::In => return membership(&a, right, pos, env, values),
        _ => {}
    }
    let b = deref(&item(right, env, values)?)?;
    let a = deref(&a)?;
    if let BinOp::Regex(how) = op {
        let Some(text) = string(&a) else {
            return at_item(&a, super::check::needs_string(&describe(&a.value)));
        };
        let ValueKind::Regex(regex) = &b.value.kind else {
            return at_item(&b, super::check::needs_regex(&describe(&b.value)));
        };
        return Ok(Val::One(boolean(regex.is_match(how, text), pos)));
    }
    if op.is_arithmetic() {
        return Ok(Val::One(arithmetic(op, &a, &b, pos)?));
    }
    if op.is_ordering() {
        let ordering = order(op.symbol(), &a, &b)?;
        let result = match op {
            BinOp::Lt => ordering.is_lt(),
            BinOp::Le => ordering.is_le(),
            BinOp::Gt => ordering.is_gt(),
            _ => ordering.is_ge(),
        };
        return Ok(Val::One(boolean(result, pos)));
    }
    let same = equal(&a, &b)?;
    Ok(Val::One(boolean(if op == BinOp::Eq { same } else { !same }, pos)))
}

/// Whether `x` is in an array, or in a range, which `in` and `contains` both ask.
fn membership(x: &Item, set: &Expr, pos: Pos, env: &Env, values: &mut Option<Stream>) -> R<Val> {
    let x = deref(x)?;
    let found = match &set.kind {
        ExprKind::Range { .. } => in_range(&x, set, env, values)?,
        _ => in_array(&x, &deref(&item(set, env, values)?)?)?,
    };
    Ok(Val::One(boolean(found, pos)))
}

fn in_array(x: &Item, set: &Item) -> R<bool> {
    let Some(items) = elements(set) else {
        return at_item(
            set,
            format!(
                "in needs an array or a range on its right, and was given {}",
                describe_item(set)
            ),
        );
    };
    for (at, v) in items.iter().enumerate() {
        if equal(x, &typed_part(set, at, v, element_type(set)))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `x` is in a range, by two comparisons. Nothing is built, so it works for anything that `<` works on,
/// including a `Float`.
fn in_range(x: &Item, range: &Expr, env: &Env, values: &mut Option<Stream>) -> R<bool> {
    let ExprKind::Range { start, end, inclusive } = &range.kind else {
        return at_query(range.pos, super::check::RANGE_NOT_A_VALUE);
    };
    let low = deref(&item(start, env, values)?)?;
    let high = deref(&item(end, env, values)?)?;
    // Both comparisons are made, so that a bound that does not compare with `x` is an error whatever `x` is.
    let from = order("in", x, &low)?;
    let to = order("in", x, &high)?;
    Ok(from.is_ge() && if *inclusive { to.is_le() } else { to.is_lt() })
}

/// A method of a range: `contains`, and `iter` for a range of whole numbers.
fn range_method(range: &Expr, name: &str, args: &[Expr], pos: Pos, env: &Env, values: &mut Option<Stream>) -> R<Val> {
    let ExprKind::Range { start, end, inclusive } = &range.kind else {
        return at_query(range.pos, super::check::RANGE_NOT_A_VALUE);
    };
    match name {
        "contains" => {
            let Some(arg) = args.first() else {
                return at_query(pos, "contains takes a value");
            };
            let x = deref(&item(arg, env, values)?)?;
            Ok(Val::One(boolean(in_range(&x, range, env, values)?, pos)))
        }
        "iter" => {
            let low = deref(&item(start, env, values)?)?;
            let high = deref(&item(end, env, values)?)?;
            for bound in [&low, &high] {
                if number(bound).is_none() {
                    return at_item(
                        bound,
                        format!(
                            "Only a range of whole numbers can be iterated, and this is {}",
                            describe(&bound.value)
                        ),
                    );
                }
            }
            let (kind, from, to) = unify(&low, &high, "in a range with")?;
            if kind == NumKind::Float {
                return at_item(
                    &low,
                    "A Float range cannot be iterated; use in or contains to ask whether a value is inside it",
                );
            }
            // The ends are expected to fit the native types that a Nat and an Int map to, a `u64` and an `i64`, so that
            // the elements can be counted in an `i128`. An end that is outside both is an error, and not a panic.
            let whole = |bound: &Item, text: &str| match text.parse::<i128>() {
                Ok(n) if (i128::from(i64::MIN)..=i128::from(u64::MAX)).contains(&n) => Ok(n),
                _ => at_item(
                    bound,
                    format!(
                        "A range that is iterated must have ends that fit in 64 bits, as a Nat or an Int does, \
                         and {} does not",
                        text
                    ),
                ),
            };
            let (from, to) = (whole(&low, &from)?, whole(&high, &to)?);
            let to = if *inclusive { to + 1 } else { to };
            let ty = if kind == NumKind::Int { Ty::Int } else { Ty::Nat };
            let src = query_src();
            Ok(Val::Many(Box::new((from..to).map(move |n| {
                // An Int that is not negative is written with a plus sign, as the data format does, so that its kind
                // survives being collected and read again, which keeps the text and not the type.
                let text = if kind == NumKind::Int && n >= 0 {
                    format!("+{}", n)
                } else {
                    n.to_string()
                };
                let mut one = num_value(text, pos, &src, false);
                one.ty = Some(ty.clone());
                Ok(one)
            }))))
        }
        _ => at_query(pos, format!("A range has no method {}", name)),
    }
}

/// How two values are ordered, by `<` or by `in`, which `symbol` names in an error: numbers, strings, or dates and
/// times of one type.
fn order(symbol: &str, a: &Item, b: &Item) -> R<Ordering> {
    Ok(
        match (string(a), string(b), temporal_order(&a.value.kind, &b.value.kind)) {
            (Some(x), Some(y), _) => x.cmp(y),
            (_, _, Some(ordering)) => ordering,
            _ => {
                if TemporalType::of(&a.value.kind).is_some() && TemporalType::of(&b.value.kind).is_some() {
                    return at_item(
                        a,
                        format!(
                            "{} is compared with {}, and they have no common type",
                            capitalised(&describe(&a.value)),
                            describe(&b.value)
                        ),
                    );
                }
                for operand in [a, b] {
                    if number(operand).is_none() {
                        return at_item(
                            operand,
                            format!(
                                "{} compares numbers, strings, dates or times, and this is {}",
                                symbol,
                                describe(&operand.value)
                            ),
                        );
                    }
                }
                let (_, x, y) = unify(a, b, "compared with")?;
                number::compare(&x, &y).map_err(num_error(a))?
            }
        },
    )
}

/// How two dates or times of one type are ordered, or `None` if they are not both of one such type.
fn temporal_order(a: &ValueKind, b: &ValueKind) -> Option<Ordering> {
    Some(match (a, b) {
        (ValueKind::Date { value: p, .. }, ValueKind::Date { value: q, .. }) => p.cmp(q),
        (ValueKind::TimeOfDay { value: p, .. }, ValueKind::TimeOfDay { value: q, .. }) => p.cmp(q),
        (ValueKind::DateTime { value: p, .. }, ValueKind::DateTime { value: q, .. }) => p.cmp(q),
        (ValueKind::OffsetDateTime { value: p, .. }, ValueKind::OffsetDateTime { value: q, .. }) => p.cmp(q),
        _ => return None,
    })
}

/// Whether two values are equal, structurally. Numbers must be of one kind, a literal adapting, and values of
/// different kinds are an error, as they have no common type.
fn equal(a: &Item, b: &Item) -> R<bool> {
    let a = &deref(a)?;
    let b = &deref(b)?;
    let mismatch = || {
        let (blamed, other) = if a.lit && !b.lit { (b, a) } else { (a, b) };
        at_item(
            blamed,
            format!(
                "{} is compared with {}, and they have no common type",
                capitalised(&describe_item(blamed)),
                describe_item(other)
            ),
        )
    };
    match (&a.value.kind, &b.value.kind) {
        (
            ValueKind::Nat(_) | ValueKind::Int(_) | ValueKind::Float(_),
            ValueKind::Nat(_) | ValueKind::Int(_) | ValueKind::Float(_),
        ) => {
            let (_, p, q) = unify(a, b, "compared with")?;
            Ok(number::compare(&p, &q).map_err(num_error(a))?.is_eq())
        }
        (ValueKind::Str(p), ValueKind::Str(q)) => Ok(p == q),
        (ValueKind::Regex(p), ValueKind::Regex(q)) => Ok(p == q),
        // Two dates or times of one type are equal by what they say, however they are spelt.
        (p, q) if temporal_order(p, q).is_some() => Ok(temporal_order(p, q) == Some(Ordering::Equal)),
        (ValueKind::Array(p), ValueKind::Array(q)) => sequence(a, p, b, q),
        (ValueKind::Record(p), ValueKind::Record(q)) => members(a, p, b, q),
        (ValueKind::Tagged { name: n, body: p }, ValueKind::Tagged { name: m, body: q }) => {
            if canonical(n) != canonical(m) {
                return Ok(false);
            }
            match (p, q) {
                (None, None) => Ok(true),
                (Some(TaggedBody::Record(p)), Some(TaggedBody::Record(q))) => members(a, p, b, q),
                (Some(TaggedBody::Array(p)), Some(TaggedBody::Array(q))) => sequence(a, p, b, q),
                (Some(TaggedBody::Tuple(p)), Some(TaggedBody::Tuple(q))) => tuples(a, n, p, b, m, q),
                _ => Ok(false),
            }
        }
        _ => mismatch(),
    }
}

/// Whether the arguments of two values of one tuple constructor are equal. With the types it is the parameters that are
/// compared, defaults included, so that how the arguments are written does not matter. Without them only the text is
/// there to compare.
fn tuples(a: &Item, n: &str, p: &[Argument], b: &Item, m: &str, q: &[Argument]) -> R<bool> {
    if let Some((params, _)) = typing().and_then(|t| t.types.tuple_params(n, a.ty.as_ref())) {
        for index in 0..params.len() {
            let x = argument(a, n, p, Param::At(index))?;
            let y = argument(b, m, q, Param::At(index))?;
            if !equal(&x, &y)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    if p.len() != q.len() {
        return Ok(false);
    }
    for (at, (u, v)) in p.iter().zip(q).enumerate() {
        if u.name != v.name || !equal(&typed_part(a, at, &u.value, None), &typed_part(b, at, &v.value, None))? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn sequence(a: &Item, p: &[Value], b: &Item, q: &[Value]) -> R<bool> {
    if p.len() != q.len() {
        return Ok(false);
    }
    let (ta, tb) = (element_type(a), element_type(b));
    for (at, (u, v)) in p.iter().zip(q).enumerate() {
        if !equal(&typed_part(a, at, u, ta.clone()), &typed_part(b, at, v, tb.clone()))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether the members of two records, or of two values of one constructor, are equal. With the types a field that one
/// of them leaves out is its default, and one that both leave out is equal. Without them only the text is there to
/// compare.
fn members(a: &Item, p: &[Member], b: &Item, q: &[Member]) -> R<bool> {
    let defaults = matches!(a.value.kind, ValueKind::Tagged { .. }) && typing().is_some();
    if p.len() != q.len() && !defaults {
        return Ok(false);
    }
    for (i, m) in p.iter().enumerate() {
        match q.iter().position(|n| n.name == m.name) {
            Some(j) => {
                let x = typed_part(a, i, &m.value, field_type(a, &m.name));
                let y = typed_part(b, j, &q[j].value, field_type(b, &m.name));
                if !equal(&x, &y)? {
                    return Ok(false);
                }
            }
            None if !defaults => return Ok(false),
            None => match left_out_field(b, &m.name)? {
                Some(y) if equal(&typed_part(a, i, &m.value, field_type(a, &m.name)), &y)? => {}
                _ => return Ok(false),
            },
        }
    }
    if defaults {
        for (j, n) in q.iter().enumerate().filter(|(_, n)| p.iter().all(|m| m.name != n.name)) {
            match left_out_field(a, &n.name)? {
                Some(x) if equal(&x, &typed_part(b, j, &n.value, field_type(b, &n.name)))? => {}
                _ => return Ok(false),
            }
        }
    }
    Ok(true)
}

/// Matches an item against a pattern. `Some` with the names bound if it matches, `None` if it does not, and an error
/// if the value is of a kind that the pattern could never match, which is a type error.
pub fn bind(pattern: &Pattern, of: &Item, env: &Env) -> R<Option<Env>> {
    let wrong = |what: &str| {
        at_item(
            of,
            format!(
                "The pattern is {}, but this is {}, so they have no common type",
                what,
                describe(&of.value)
            ),
        )
    };
    match &pattern.kind {
        PatternKind::Wild => Ok(Some(env.clone())),
        PatternKind::Bind(name) => Ok(Some(env.with(name, of.clone()))),
        PatternKind::At(name, inner) => Ok(bind(inner, of, env)?.map(|e| e.with(name, of.clone()))),
        PatternKind::Or(alternatives) => {
            for p in alternatives {
                if let Some(e) = bind(p, of, env)? {
                    return Ok(Some(e));
                }
            }
            Ok(None)
        }
        PatternKind::Lit(lit) => {
            let kind = match lit {
                Lit::Nat(t) => ValueKind::Nat(t.clone()),
                Lit::Int(t) => ValueKind::Int(t.clone()),
                Lit::Float(t) => ValueKind::Float(t.clone()),
                Lit::Str(t) => ValueKind::Str(t.clone()),
                Lit::Fenced(kind) => kind.clone(),
            };
            let lit_item = made(kind, pattern.pos, &query_src(), true);
            Ok(equal(of, &lit_item)?.then(|| env.clone()))
        }
        PatternKind::Ctor { name, body } => {
            let of = &deref(of)?;
            let ValueKind::Tagged {
                name: found,
                body: value_body,
            } = &of.value.kind
            else {
                return wrong(&format!("the constructor {}", name));
            };
            if canonical(found) != canonical(name) {
                return Ok(None);
            }
            match (body, value_body) {
                (None, None) => Ok(Some(env.clone())),
                (None, Some(_)) => at_item(
                    of,
                    format!(
                        "{} has a body, which the pattern must match, as in {} {{ .. }} or {}(..)",
                        found, name, name
                    ),
                ),
                (Some(_), None) => at_item(of, format!("{} has no body, but the pattern gives one", found)),
                (Some(PatBody::Record { fields, rest }), Some(TaggedBody::Record(ms))) => {
                    bind_members(fields, *rest, ms, of, env)
                }
                (Some(PatBody::Array { items, rest, rest_as }), Some(TaggedBody::Array(vs))) => {
                    bind_items(items, *rest, rest_as, vs, of, env)
                }
                (Some(PatBody::Tuple { args, rest }), Some(TaggedBody::Tuple(vs))) => {
                    bind_args(args, *rest, vs, found, of, env)
                }
                _ => at_item(
                    of,
                    format!("This {} has a different kind of body from the pattern", found),
                ),
            }
        }
        // The parts are bound with the item that a const expands to, which carries the type that they are read by.
        PatternKind::Record { fields, rest } => {
            let of = &deref(of)?;
            match &of.value.kind {
                ValueKind::Record(ms) => bind_members(fields, *rest, ms, of, env),
                _ => wrong("a record"),
            }
        }
        PatternKind::Array { items, rest, rest_as } => {
            let of = &deref(of)?;
            match &of.value.kind {
                ValueKind::Array(vs) => bind_items(items, *rest, rest_as, vs, of, env),
                _ => wrong("an array"),
            }
        }
    }
}

fn bind_members(fields: &[FieldPat], rest: bool, ms: &[Member], of: &Item, env: &Env) -> R<Option<Env>> {
    if !rest {
        // Typed, the pattern is against the fields that are declared, so it must mention one that was left out as well.
        let optional = match (&of.value.kind, typing()) {
            (ValueKind::Tagged { name, .. }, Some(typing)) => typing.types.optional_fields(name, of.ty.as_ref()),
            _ => Vec::new(),
        };
        let mut names = ms.iter().map(|m| &m.name).chain(optional.iter().map(|(name, _)| name));
        if let Some(extra) = names.find(|name| !fields.iter().any(|f| f.name == **name)) {
            return at_item(
                of,
                format!(
                    "This has the field {}, which the pattern does not mention; add .. to ignore it",
                    extra
                ),
            );
        }
    }
    let mut env = env.clone();
    for f in fields {
        let value = match ms.iter().position(|m| m.name == f.name) {
            Some(at) => typed_part(of, at, &ms[at].value, field_type(of, &f.name)),
            None => match left_out_field(of, &f.name)? {
                Some(default) => default,
                None => return at_item(of, format!("This has no field {}", f.name)),
            },
        };
        match bind(&f.pattern, &value, &env)? {
            Some(e) => env = e,
            None => return Ok(None),
        }
    }
    Ok(Some(env))
}

fn bind_items(
    items: &[Pattern],
    rest: bool,
    rest_as: &Option<String>,
    vs: &[Value],
    of: &Item,
    env: &Env,
) -> R<Option<Env>> {
    if vs.len() < items.len() || (!rest && vs.len() != items.len()) {
        return Ok(None);
    }
    let ty = element_type(of);
    let mut env = env.clone();
    for (at, (p, v)) in items.iter().zip(vs).enumerate() {
        match bind(p, &typed_part(of, at, v, ty.clone()), &env)? {
            Some(e) => env = e,
            None => return Ok(None),
        }
    }
    // The rest is a new array of the elements that the pattern does not name, as a slice is in Rust.
    if let Some(name) = rest_as {
        let others = Value {
            pos: of.value.pos,
            kind: ValueKind::Array(vs[items.len()..].to_vec()),
        };
        let rest_ty = ty.map(|t| Ty::Array(Rc::new(t)));
        let mut others = beside(of, &others, rest_ty);
        // The rest keeps the origins of the elements that it takes, which are relative to the same source.
        others.parts = parts_of(
            (items.len()..vs.len())
                .map(|at| of.parts.as_ref().and_then(|parts| parts.get(at)).and_then(Clone::clone))
                .collect(),
        );
        env = env.with(name, others);
    }
    Ok(Some(env))
}

fn bind_args(args: &[ArgPat], rest: bool, vs: &[Argument], ctor: &str, of: &Item, env: &Env) -> R<Option<Env>> {
    // Typed, the pattern is against the parameters, however the arguments were written; untyped, against the
    // arguments as they are written.
    let typed_count = typing().and_then(|t| t.types.tuple_params(ctor, of.ty.as_ref()).map(|(p, _)| p.len()));
    if !rest {
        let mentioned = args.len();
        let all = match typed_count {
            Some(count) => mentioned == count,
            None => {
                let positional = vs.iter().filter(|a| a.name.is_none()).count();
                let pattern_positional = args.iter().filter(|a| a.name.is_none()).count();
                pattern_positional == positional && mentioned == vs.len()
            }
        };
        if !all {
            return at_item(
                of,
                format!(
                    "The pattern does not mention every argument of this {}; add .. to ignore the rest",
                    shown(ctor)
                ),
            );
        }
    }
    let mut env = env.clone();
    let mut next_position = 0;
    for a in args {
        let param = match &a.name {
            None => {
                next_position += 1;
                Param::At(next_position - 1)
            }
            Some(name) => Param::Named(name),
        };
        let value = argument(of, ctor, vs, param)?;
        match bind(&a.pattern, &value, &env)? {
            Some(e) => env = e,
            None => return Ok(None),
        }
    }
    Ok(Some(env))
}
