//! Validates values against the `where` clauses of their constructors. It is a part of the evaluator, since a clause is
//! a query expression that sees the fields of a value as a typed query sees them, with defaults, consts and widening.

use super::*;
use crate::ast::{ConstDecl, WhereClause};
use crate::codec::Step;
use crate::parser::Parsed;
use crate::query::lexer::{Lexer, Tok, Token};
use crate::query::types::{ConstScope, Unbuilt};

/// The most characters of a value that a message shows.
const SHOWN_VALUE: usize = 60;

/// The `where` clauses of the types, ready to be evaluated.
pub struct Validator {
    typing: Rc<Typing>,
    /// The clause of each constructor that has one, by the canonical name.
    clauses: HashMap<String, Rc<Clause>>,
    /// The consts whose values have been validated.
    sound: HashSet<String>,
    /// The consts that a walk has met that are not yet validated, each with the constructor whose clause needs it, or
    /// with none if it is a part of the value.
    missing: Vec<(String, Option<String>)>,
    /// The steps to the value that was last found to fail, from the innermost out.
    steps: Vec<Step>,
}

struct Clause {
    /// The names of the fields and parameters that the clause sees bare.
    fields: Vec<String>,
    /// The name of the types file that holds the clause, if a failure is to say where the clause is. Generated code
    /// has no types files.
    file: Option<String>,
    /// The consts that the expression refers to, which have to be validated before it can rely on them.
    consts: Vec<String>,
    conjuncts: Vec<Conjunct>,
}

/// A part of a clause between its top-level `and`s.
struct Conjunct {
    expr: Expr,
    /// The source text, on one line.
    text: String,
    pos: Pos,
    /// What a failure shows the value of: the text and the expression.
    shown: Vec<(String, Expr)>,
}

type Checked = Result<(), Box<Diagnostic>>;

/// Why the default of a type is not known to pass the clause of its constructor.
#[derive(Debug, Clone)]
pub enum Unproven {
    /// It does not pass, as the message says.
    Fails(Box<Diagnostic>),
    /// The clause was not tried, since the default could not be built.
    Untried(Unbuilt),
}

impl Validator {
    /// Prepares the clauses of types that have been checked. It is `None` if there is no clause, and then no value
    /// needs to be walked.
    pub fn new(names: &[&str], parsed: &[Parsed], env: &dyn ConstScope) -> Result<Option<Validator>, Diagnostic> {
        let mut clauses = HashMap::new();
        for (index, file) in parsed.iter().enumerate() {
            let Parsed::Types(file) = file else { continue };
            for variant in file.enums.iter().flat_map(|decl| &decl.variants) {
                let Some(clause) = &variant.where_clause else {
                    continue;
                };
                let expr = crate::query::where_resolved(clause, variant)?;
                let mut fields = crate::query::where_names(variant);
                fields.remove(0);
                let compiled = Clause {
                    conjuncts: conjuncts(clause, &expr, &fields),
                    fields,
                    file: Some(names[index]).filter(|name| !name.is_empty()).map(str::to_string),
                    consts: crate::query::constructor_names(&expr)
                        .into_iter()
                        .map(|(name, _)| name)
                        .filter(|name| is_const(name))
                        .collect(),
                };
                clauses.insert(variant.name.clone(), Rc::new(compiled));
            }
        }
        if clauses.is_empty() {
            return Ok(None);
        }
        let typing = Rc::new(Typing {
            types: Types::from_parsed(parsed, env),
            names_source: 0,
            const_nodes: Default::default(),
            must_tell: false,
        });
        Ok(Some(Validator {
            typing,
            clauses,
            sound: HashSet::new(),
            missing: Vec::new(),
            steps: Vec::new(),
        }))
    }

    /// Validates a value that has been type-checked, from the inside out, and stops at the first clause that fails.
    /// The type is the one that the check inferred, if it could be worked out.
    pub fn validate(&mut self, value: &Value, ty: Option<Ty>, src: &str) -> Checked {
        let item = Item {
            value: value.clone(),
            src: Rc::from(src),
            lit: false,
            ty: Some(ty.unwrap_or_else(|| self.typing.types.type_of(value))),
            file: 0,
            parts: None,
        };
        let typing = Some(self.typing.clone());
        self.steps.clear();
        with_typing(typing, || self.walk(&item))?;
        // Every const is validated when its file is read, so this is a defensive check that no value is passed with a
        // part of it left out of the validation.
        match self.missing.pop() {
            None => Ok(()),
            Some((name, _)) => Err(Box::new(Diagnostic::new(
                src,
                value.pos,
                format!("The const {} has not been validated", name),
            ))),
        }
    }

    /// Tries the clause of the constructor of the default of an enum on that default, if it has a clause. The clauses
    /// of what is inside the default are not tried, so the caller tries those of the types inside first.
    pub fn default_holds(&mut self, ty: &Ty, pos: Pos) -> Result<(), Unproven> {
        let Ty::Enum(name, _) = ty else { return Ok(()) };
        let first = self.typing.types.enum_decl(name).and_then(|decl| decl.variants.first());
        let Some(ctor) = first.map(|variant| variant.name.clone()) else {
            return Ok(());
        };
        // Nothing is built for a constructor without a clause, so its size does not matter.
        if !self.clauses.contains_key(&ctor) {
            return Ok(());
        }
        let value = self.typing.types.build_default(ty, pos).map_err(Unproven::Untried)?;
        let item = Item {
            value,
            src: Rc::from(""),
            lit: false,
            ty: Some(ty.clone()),
            file: 0,
            parts: None,
        };
        let typing = Some(self.typing.clone());
        with_typing(typing, || self.holds(&item, &ctor)).map_err(Unproven::Fails)?;
        // Every const has been validated by the time that this is called, so this is a defensive check that no clause
        // is taken to hold when it was put off.
        match self.missing.pop() {
            None => Ok(()),
            Some((name, _)) => {
                let message = format!("{} needs the const {}, which has not been validated", ctor, name);
                Err(Unproven::Fails(Box::new(Diagnostic::new("", pos, message))))
            }
        }
    }

    /// Sets the most nodes that the default of an omitted argument or field may have.
    pub fn set_default_limit(&mut self, limit: usize) {
        // Nothing else holds the types between walks, which is when this is called.
        if let Some(typing) = Rc::get_mut(&mut self.typing) {
            typing.types.set_default_limit(limit);
        }
    }

    /// Takes the consts to be valid, for a caller that knows that they have been validated.
    pub fn assume_consts<'c>(&mut self, names: impl IntoIterator<Item = &'c str>) {
        self.sound.extend(names.into_iter().map(str::to_string));
    }

    /// The steps to the value of the last failure, from the innermost out.
    pub fn take_failure(&mut self) -> Vec<Step> {
        std::mem::take(&mut self.steps)
    }

    /// Notes the step by which a failure passes out of a part of a value.
    fn out_of(&mut self, step: Step) -> impl FnOnce(Box<Diagnostic>) -> Box<Diagnostic> + '_ {
        move |e| {
            self.steps.push(step);
            e
        }
    }

    /// Validates every const, and returns the errors with the indexes of the sources of the types files that declare
    /// them. A const is validated after those that it needs. The order is found with a stack of its own, since a chain
    /// of consts can be longer than the call stack is deep: a walk of a value notes the consts that it lacks, and is
    /// made again once they are validated.
    pub fn consts(&mut self, declared: &[(usize, &str, &ConstDecl)]) -> Vec<(usize, Diagnostic)> {
        let by_name: HashMap<&str, (usize, &str, &ConstDecl)> =
            declared.iter().map(|&found| (found.2.name.as_str(), found)).collect();
        let mut errors = Vec::new();
        let mut failed: HashSet<String> = HashSet::new();
        // The consts that are waiting for others, which are those on the way from the first to the one in hand.
        let mut waiting: HashSet<String> = HashSet::new();
        for &(_, _, first) in declared {
            let mut stack: Vec<(String, Option<String>)> = vec![(first.name.clone(), None)];
            while let Some((name, _)) = stack.last().cloned() {
                let found = by_name
                    .get(name.as_str())
                    .filter(|_| !self.sound.contains(&name) && !failed.contains(&name));
                let Some(&(source, file, constant)) = found else {
                    stack.pop();
                    continue;
                };
                let outcome = self.constant_value(file, constant);
                let missing = std::mem::take(&mut self.missing);
                match outcome {
                    Err(mut e) => {
                        add_note(&mut e, format!("in the const {}", name));
                        errors.push((source, *e));
                        failed.insert(name.clone());
                    }
                    Ok(()) if missing.is_empty() => {
                        self.sound.insert(name.clone());
                    }
                    Ok(()) if missing.iter().any(|(needed, _)| failed.contains(needed)) => {
                        // The error is that of the const that is needed, and has been reported.
                        failed.insert(name.clone());
                    }
                    Ok(()) => {
                        waiting.insert(name.clone());
                        let circular = missing.iter().find(|(needed, _)| waiting.contains(needed));
                        let Some((needed, through)) = circular else {
                            stack.extend(missing);
                            continue;
                        };
                        // A cycle of values alone is refused earlier, so one of the steps of this one is a clause.
                        let through = through
                            .clone()
                            .or_else(|| stack.iter().rev().find_map(|(_, c)| c.clone()));
                        errors.push((source, circle(by_name.get(needed.as_str()), needed, through)));
                        failed.insert(name.clone());
                    }
                }
                waiting.remove(&name);
                stack.pop();
            }
        }
        errors
    }

    /// Walks the value of a const once.
    fn constant_value(&mut self, file: &str, constant: &ConstDecl) -> Checked {
        let item = Item {
            value: constant.value.clone(),
            src: Rc::from(file),
            lit: false,
            ty: self
                .typing
                .types
                .constant(&constant.name)
                .and_then(|(_, ty)| ty.clone()),
            file: 0,
            parts: None,
        };
        let typing = Some(self.typing.clone());
        with_typing(typing, || self.walk(&item))
    }

    fn walk(&mut self, item: &Item) -> Checked {
        match &item.value.kind {
            ValueKind::Array(items) => self.elements(item, items),
            ValueKind::Record(members) => self.members(item, members),
            ValueKind::Tagged { name, body: None } if crate::query::is_const_name(name) => {
                if is_const(name) && !self.sound.contains(name) {
                    self.missing.push((name.clone(), None));
                }
                Ok(())
            }
            ValueKind::Tagged { name, body } => {
                match body {
                    None => {}
                    Some(TaggedBody::Record(members)) => {
                        self.members(item, members)?;
                        self.left_out_fields(item, name, members)?;
                    }
                    Some(TaggedBody::Array(items)) => self.elements(item, items)?,
                    Some(TaggedBody::Tuple(args)) => self.arguments(item, name, args)?,
                }
                self.holds(item, name)
            }
            _ => Ok(()),
        }
    }

    fn elements(&mut self, item: &Item, items: &[Value]) -> Checked {
        let ty = element_type(item);
        items.iter().enumerate().try_for_each(|(at, v)| {
            let outcome = self.walk(&typed_part(item, at, v, ty.clone()));
            outcome.map_err(self.out_of(Step::Index(at)))
        })
    }

    fn members(&mut self, item: &Item, members: &[Member]) -> Checked {
        members.iter().enumerate().try_for_each(|(at, m)| {
            let outcome = self.walk(&typed_part(item, at, &m.value, field_type(item, &m.name)));
            outcome.map_err(self.out_of(Step::Field(m.name.clone())))
        })
    }

    /// Walks the default of each field that was left out of a constructor.
    fn left_out_fields(&mut self, item: &Item, ctor: &str, members: &[Member]) -> Checked {
        for (name, ty) in self.typing.types.optional_fields(ctor, item.ty.as_ref()) {
            if members.iter().any(|m| m.name == name) {
                continue;
            }
            let child = default_of(item, ty).map_err(|e| failure(item, e))?;
            let outcome = self.walk(&child).map_err(self.out_of(Step::Field(name)));
            outcome.map_err(|mut e| {
                add_note(&mut e, format!("in the default of a field that {} leaves out", ctor));
                e
            })?;
        }
        Ok(())
    }

    /// Walks every parameter of a tuple constructor, with its default if it was left out.
    fn arguments(&mut self, item: &Item, ctor: &str, args: &[Argument]) -> Checked {
        let params = self.typing.types.tuple_params(ctor, item.ty.as_ref());
        let count = params.as_ref().map_or(args.len(), |(params, _)| params.len());
        let names: Vec<Option<String>> =
            params.map_or_else(Vec::new, |(params, _)| params.iter().map(|p| p.name.clone()).collect());
        for n in 0..count {
            let child = argument(item, ctor, args, Param::At(n)).map_err(|e| failure(item, e))?;
            // A default is not one of the arguments that are written. A value that was read from another notation can
            // have an argument at the position of its constructor, so the position does not tell.
            let left_out = !args.iter().any(|a| a.value == child.value);
            let step = match names.get(n).cloned().flatten() {
                Some(name) => Step::Field(name),
                None => Step::Position(n),
            };
            let outcome = self.walk(&child).map_err(self.out_of(step));
            outcome.map_err(|mut e| {
                if left_out {
                    add_note(
                        &mut e,
                        format!("in the default of an argument that {} leaves out", ctor),
                    );
                }
                e
            })?;
        }
        Ok(())
    }

    /// Evaluates the clause of a constructor on a value of it, whose parts have passed.
    fn holds(&mut self, item: &Item, ctor: &str) -> Checked {
        let Some(clause) = self.clauses.get(ctor).cloned() else {
            return Ok(());
        };
        for name in &clause.consts {
            if !self.sound.contains(name) {
                self.missing.push((name.clone(), Some(ctor.to_string())));
            }
        }
        // A clause relies on what is inside the value and on the consts that it uses, so it waits for all of them.
        if !self.missing.is_empty() {
            return Ok(());
        }
        let mut env = Env(None).with("self", item.clone());
        for name in &clause.fields {
            env = env.with(name, field(item, name).map_err(|e| failure(item, e))?);
        }
        for conjunct in &clause.conjuncts {
            let why = match eval(&conjunct.expr, &env, &mut None) {
                Ok(Val::One(result)) => match &result.value.kind {
                    ValueKind::Tagged { name, body: None } if canonical(name) == "true" => continue,
                    ValueKind::Tagged { name, body: None } if canonical(name) == "false" => values(conjunct, &env),
                    _ => format!(", which gives {} and not a Bool", describe_item(&result)),
                },
                Ok(Val::Many(_)) => ", which gives an iterator and not a Bool".to_string(),
                Err(Failure::Error(e)) => format!(", which cannot be evaluated: {}", e.message),
                Err(Failure::Input(message)) => format!(", which cannot be evaluated: {}", message),
            };
            let message = format!("{} fails its where clause: {}{}", ctor, conjunct.text, why);
            let mut diagnostic = Diagnostic::new(&item.src, item.value.pos, message);
            if let Some(file) = &clause.file {
                let note = format!(
                    "the where is at {}, line {}, col {}",
                    file, conjunct.pos.line, conjunct.pos.col
                );
                diagnostic = diagnostic.with_note(note);
            }
            return Err(Box::new(diagnostic));
        }
        Ok(())
    }
}

/// Whether a name is that of a const of the types, and not one of those of the prelude that are values of their own.
fn is_const(name: &str) -> bool {
    crate::query::is_const_name(name) && !matches!(canonical(name), "true" | "false" | "None")
}

/// Adds to what a diagnostic says after its position.
fn add_note(diagnostic: &mut Diagnostic, note: String) {
    diagnostic.note = Some(match diagnostic.note.take() {
        Some(earlier) => format!("{}; {}", note, earlier),
        None => note,
    });
}

/// The error of a const whose validation needs its own value, at its declaration.
fn circle(declared: Option<&(usize, &str, &ConstDecl)>, name: &str, through: Option<String>) -> Diagnostic {
    let through = through.map_or_else(String::new, |ctor| format!(", through the where of {}", ctor));
    let message = format!(
        "The const {} cannot be validated, since that needs its own value{}",
        name, through
    );
    // Only a declared const is ever waited for.
    let (file, pos) = declared.map_or(("", Pos { line: 1, col: 1 }), |&(_, file, c)| (file, c.pos));
    Diagnostic::new(file, pos, message)
}

/// The diagnostic of a failure to read a part of a value.
fn failure(item: &Item, failure: Failure) -> Box<Diagnostic> {
    Box::new(match failure {
        Failure::Error(e) => e,
        Failure::Input(message) => Diagnostic::new(&item.src, item.value.pos, message),
    })
}

/// The values that a message about a false conjunct shows, as `, with lo = 3, hi = 2`.
fn values(conjunct: &Conjunct, env: &Env) -> String {
    let shown: Vec<String> = conjunct
        .shown
        .iter()
        .filter_map(|(text, expr)| match eval(expr, env, &mut None) {
            Ok(Val::One(item)) => {
                let item = deref(&item).unwrap_or(item);
                Some(format!("{} = {}", text, written(&item.value)))
            }
            _ => None,
        })
        .collect();
    if shown.is_empty() {
        String::new()
    } else {
        format!(", with {}", shown.join(", "))
    }
}

/// A value as a message shows it: on one line, with its names bare, and cut short if it is long.
fn written(value: &Value) -> String {
    let bare = crate::query::show_names(value, &|name| shown(name).to_string());
    let text = crate::values_text::render(&bare, true);
    let text = text.trim_end().trim_end_matches(';');
    if text.chars().count() <= SHOWN_VALUE {
        return text.to_string();
    }
    text.chars().take(SHOWN_VALUE).chain(['…']).collect()
}

/// The source text of a clause, by the positions of its tokens.
struct Source<'a> {
    chars: Vec<char>,
    positions: Vec<Pos>,
    tokens: &'a [Token],
}

impl Source<'_> {
    /// The text of a run of tokens on one line, without the comments that were between them.
    fn text(&self, tokens: &[Token]) -> String {
        let at = |pos: Pos| {
            self.positions
                .partition_point(|p| (p.line, p.col) < (pos.line, pos.col))
        };
        let mut text = String::new();
        let mut end = None;
        for token in tokens {
            if end.is_some_and(|end| end != token.pos) {
                text.push(' ');
            }
            text.extend(&self.chars[at(token.pos)..at(token.end)]);
            end = Some(token.end);
        }
        text
    }
}

/// How a token changes the depth of the brackets.
fn bracket(token: &Token) -> i32 {
    match token.tok {
        Tok::Punct("(" | "[" | "{") => 1,
        Tok::Punct(")" | "]" | "}") => -1,
        _ => 0,
    }
}

/// Splits a clause at the `and`s that are at its top: in the chain at the root of the expression, and in no bracket.
fn conjuncts(clause: &WhereClause, expr: &Expr, fields: &[String]) -> Vec<Conjunct> {
    let chars: Vec<char> = clause.text.chars().collect();
    let mut tokens: Vec<Token> = Lexer::new(&chars, clause.pos).collect();
    tokens.retain(|t| t.tok != Tok::Eof);
    let mut positions = Vec::with_capacity(chars.len());
    let (mut line, mut col) = (clause.pos.line, clause.pos.col);
    for c in &chars {
        positions.push(Pos { line, col });
        (line, col) = if *c == '\n' { (line + 1, 1) } else { (line, col + 1) };
    }
    let mut depth = 0;
    let top: HashSet<(u32, u32)> = tokens
        .iter()
        .filter_map(|t| {
            depth += bracket(t);
            (depth == 0).then_some((t.pos.line, t.pos.col))
        })
        .collect();
    let mut leaves = Vec::new();
    let mut cuts = Vec::new();
    split(expr, &top, &mut leaves, &mut cuts);
    let source = Source {
        chars,
        positions,
        tokens: &tokens,
    };
    let mut start = 0;
    let ends = cuts
        .iter()
        .filter_map(|cut| source.tokens.iter().position(|t| t.pos == *cut))
        .chain(std::iter::once(source.tokens.len()));
    leaves
        .into_iter()
        .zip(ends)
        .map(|(leaf, end)| {
            let part = &source.tokens[start..end];
            start = end + 1;
            Conjunct {
                expr: leaf.clone(),
                text: source.text(part),
                pos: part.first().map_or(clause.pos, |t| t.pos),
                shown: shown_parts(&source, part, leaf, fields),
            }
        })
        .collect()
}

/// Gathers the parts of a chain of `and`s, and where each `and` that divides two of them is.
fn split<'e>(expr: &'e Expr, top: &HashSet<(u32, u32)>, leaves: &mut Vec<&'e Expr>, cuts: &mut Vec<Pos>) {
    match &expr.kind {
        ExprKind::Binary(BinOp::And, left, right) if top.contains(&(expr.pos.line, expr.pos.col)) => {
            split(left, top, leaves, cuts);
            cuts.push(expr.pos);
            split(right, top, leaves, cuts);
        }
        _ => leaves.push(expr),
    }
}

/// What a failure of a conjunct shows: the operands of a comparison that are not written out, and otherwise the fields
/// that the conjunct names.
fn shown_parts(source: &Source, mut part: &[Token], expr: &Expr, fields: &[String]) -> Vec<(String, Expr)> {
    if let ExprKind::Binary(op, left, right) = &expr.kind {
        use BinOp::{Eq, Ge, Gt, In, Le, Lt, Ne, Regex};
        if matches!(op, Eq | Ne | Lt | Le | Gt | Ge | In | Regex(_)) {
            // Parentheses around the whole comparison are not a part of either operand.
            while !part.iter().any(|t| t.pos == expr.pos && operator_at_top(part, t)) && part.len() > 2 {
                part = &part[1..part.len() - 1];
            }
            let Some(at) = part.iter().position(|t| t.pos == expr.pos) else {
                return Vec::new();
            };
            let mut shown = Vec::new();
            if !written_out(left) {
                shown.push((source.text(&part[..at]), (**left).clone()));
            }
            if !written_out(right) && !matches!(op, Regex(_)) {
                shown.push((source.text(&part[at + 1..]), (**right).clone()));
            }
            return shown;
        }
    }
    // A name that a closure or a pattern binds is not the field of that name. The names that are free are the ones that
    // become consts when nothing is taken to be bound.
    let mut free = expr.clone();
    crate::query::free_names_are_consts(&mut free, &mut Vec::new());
    let free: HashSet<String> = crate::query::constructor_names(&free)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let mut shown: Vec<(String, Expr)> = Vec::new();
    for (at, token) in part.iter().enumerate() {
        let Tok::Name(name) = &token.tok else { continue };
        let of_another = at > 0 && part[at - 1].tok == Tok::Punct(".");
        let own = (name == "self" || fields.contains(name)) && free.contains(name);
        if own && !of_another && !shown.iter().any(|(n, _)| n == name) {
            let expr = Expr {
                pos: token.pos,
                kind: ExprKind::Var(name.clone()),
            };
            shown.push((name.clone(), expr));
        }
    }
    shown
}

/// Whether a token of a run is in none of its brackets.
fn operator_at_top(part: &[Token], token: &Token) -> bool {
    part.iter().take_while(|t| t.pos != token.pos).map(bracket).sum::<i32>() == 0
}

/// Whether an operand is written out, so that its value is in the text already, or has no value of its own.
fn written_out(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::Lit(_) | ExprKind::Array(_) | ExprKind::Range { .. } | ExprKind::Ctor { body: None, .. }
    )
}
