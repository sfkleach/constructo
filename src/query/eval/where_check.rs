//! Validates values against the `where` clauses of their constructors. It is a part of the evaluator, since a clause is
//! a query expression that sees the fields of a value as a typed query sees them, with defaults, consts and widening.

use super::*;
use crate::ast::WhereClause;
use crate::parser::Parsed;
use crate::query::lexer::{lex_to_semicolon, Tok, Token};
use crate::typecheck::Env as TypeEnv;
use std::collections::HashSet;

/// The most characters of a value that a message shows.
const SHOWN_VALUE: usize = 60;

/// The `where` clauses of the types, ready to be evaluated.
pub(crate) struct Validator {
    typing: Rc<Typing>,
    /// The clause of each constructor that has one, by the canonical name.
    clauses: HashMap<String, Rc<Clause>>,
    /// The consts whose values have been validated, so that a const that is used many times is walked once.
    sound: HashSet<String>,
}

struct Clause {
    /// The names of the fields and parameters that the clause sees bare.
    fields: Vec<String>,
    /// The name of the types file that holds the clause.
    file: String,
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

impl Validator {
    /// Prepares the clauses of types that have been checked. It is `None` if there is no clause, and then no value
    /// needs to be walked.
    pub(crate) fn new(names: &[&str], parsed: &[Parsed], env: &TypeEnv) -> Result<Option<Validator>, Diagnostic> {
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
                    file: names[index].to_string(),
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
        });
        Ok(Some(Validator {
            typing,
            clauses,
            sound: HashSet::new(),
        }))
    }

    /// Validates a value that has been type-checked, from the inside out, and stops at the first clause that fails.
    /// The type is the one that the check inferred, if it could be worked out.
    pub(crate) fn validate(&mut self, value: &Value, ty: Option<Ty>, src: &str) -> Checked {
        let item = Item {
            value: value.clone(),
            src: Rc::from(src),
            lit: false,
            ty: ty.or_else(|| self.typing.types.type_of(value)),
            file: 0,
        };
        let typing = Some(self.typing.clone());
        with_typing(typing, || self.walk(&item))
    }

    fn walk(&mut self, item: &Item) -> Checked {
        match &item.value.kind {
            ValueKind::Array(items) => self.elements(item, items),
            ValueKind::Record(members) => self.members(item, members),
            ValueKind::Tagged { name, body: None } if crate::convert::is_const_name(name) => self.constant(item, name),
            ValueKind::Tagged { name, body } => {
                match body {
                    None => {}
                    Some(TaggedBody::Record(members)) => self.members(item, members)?,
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
        items
            .iter()
            .try_for_each(|v| self.walk(&typed_part(item, v, ty.clone())))
    }

    fn members(&mut self, item: &Item, members: &[Member]) -> Checked {
        members
            .iter()
            .try_for_each(|m| self.walk(&typed_part(item, &m.value, field_type(item, &m.name))))
    }

    /// Walks every parameter of a tuple constructor, with its default if it was left out.
    fn arguments(&mut self, item: &Item, ctor: &str, args: &[Argument]) -> Checked {
        let params = self.typing.types.tuple_params(ctor, item.ty.as_ref());
        let count = params.map_or(args.len(), |(params, _)| params.len());
        for n in 0..count {
            let child = argument(item, ctor, args, Param::At(n)).map_err(|e| failure(item, e))?;
            self.walk(&child)?;
        }
        Ok(())
    }

    /// Validates the value of a const, at the place where it is used.
    fn constant(&mut self, item: &Item, name: &str) -> Checked {
        if matches!(canonical(name), "true" | "false" | "None") || self.sound.contains(name) {
            return Ok(());
        }
        let value = deref(item).map_err(|e| failure(item, e))?;
        self.walk(&value).map_err(|mut e| {
            // The positions inside a const are those of its types file, so the use is what the error points at.
            e.pos = item.value.pos;
            let note = format!("in the const {}", name);
            e.note = Some(match e.note.take() {
                Some(earlier) => format!("{}; {}", note, earlier),
                None => note,
            });
            e
        })?;
        self.sound.insert(name.to_string());
        Ok(())
    }

    /// Evaluates the clause of a constructor on a value of it, whose parts have passed.
    fn holds(&mut self, item: &Item, ctor: &str) -> Checked {
        let Some(clause) = self.clauses.get(ctor).cloned() else {
            return Ok(());
        };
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
            let note = format!(
                "the where is at {}, line {}, col {}",
                clause.file, conjunct.pos.line, conjunct.pos.col
            );
            return Err(Box::new(
                Diagnostic::new(&item.src, item.value.pos, message).with_note(note),
            ));
        }
        Ok(())
    }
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
    let mut tokens = lex_to_semicolon(&chars, clause.pos);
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
    let mut shown: Vec<(String, Expr)> = Vec::new();
    for (at, token) in part.iter().enumerate() {
        let Tok::Name(name) = &token.tok else { continue };
        let of_another = at > 0 && part[at - 1].tok == Tok::Punct(".");
        let own = name == "self" || fields.contains(name);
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
