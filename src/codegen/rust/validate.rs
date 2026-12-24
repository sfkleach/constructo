//! What the generated code has for validating values against the `where` clauses of its types: a description of the
//! types as a `Schema` of the runtime, the trait that gives the type in the schema of each Rust type, `Codec::validate`,
//! and the `validate` method of each generated type.
//!
//! A value is validated by writing it as a tree, as the codec's writer does, and giving the tree to the validator of
//! the runtime, which is the one that `check` uses.

use super::super::model::{Body, Enum, FullName, Model, TypeRef};
use super::codec::{const_text, written, Target};
use super::{generic_list, Writer};
use std::collections::HashMap;

const SCHEMA: &str = "::constructo_runtime::validate";
const VIOLATION: &str = "::constructo_runtime::validate::Violation";
const VALUE: &str = "::constructo_runtime::ast::Value";
const RESULT: &str = "::std::result::Result";

/// The Rust types of the basic types, with their names.
const BASIC: [(&str, &str); 9] = [
    ("::std::primitive::u64", "Nat"),
    ("::std::primitive::i64", "Int"),
    ("::std::primitive::f64", "Float"),
    ("::std::string::String", "String"),
    ("::constructo_runtime::temporal::Date", "Date"),
    ("::constructo_runtime::temporal::TimeOfDay", "TimeOfDay"),
    ("::constructo_runtime::temporal::DateTime", "DateTime"),
    ("::constructo_runtime::temporal::OffsetDateTime", "OffsetDateTime"),
    ("::constructo_runtime::regex::Regex", "Regex"),
];

/// Which of the enums may hold a value that a `where` constrains, or `None` if there is no `where` at all. An enum
/// with type parameters may, since what it is given may have one.
pub(super) fn conditional(model: &Model) -> Option<Vec<bool>> {
    let mut may: Vec<bool> = model
        .enums
        .iter()
        .map(|e| e.constructors.iter().any(|c| c.condition.is_some()))
        .collect();
    if !may.contains(&true) {
        return None;
    }
    let index: HashMap<&FullName, usize> = model.enums.iter().enumerate().map(|(i, e)| (&e.name, i)).collect();
    for (at, decl) in model.enums.iter().enumerate() {
        may[at] |= !decl.params.is_empty();
    }
    loop {
        let mut changed = false;
        for (at, decl) in model.enums.iter().enumerate() {
            if !may[at] && parts(decl).any(|ty| reaches(model, &index, &may, ty)) {
                may[at] = true;
                changed = true;
            }
        }
        if !changed {
            return Some(may);
        }
    }
}

/// The types of the fields, parameters and elements of the constructors of an enum.
fn parts(decl: &Enum) -> impl Iterator<Item = &TypeRef> {
    decl.constructors.iter().flat_map(|c| match &c.body {
        Body::None => Vec::new(),
        Body::Tuple(parameters) => parameters.iter().map(|p| &p.ty).collect(),
        Body::Record(fields) => fields.iter().map(|f| &f.ty).collect(),
        Body::Array(element) => vec![element],
    })
}

fn reaches(model: &Model, index: &HashMap<&FullName, usize>, may: &[bool], ty: &TypeRef) -> bool {
    let reaches = |ty: &TypeRef| reaches(model, index, may, ty);
    match ty {
        TypeRef::Enum(name, args) => index.get(name).is_some_and(|&at| may[at]) || args.iter().any(reaches),
        TypeRef::Array(element) => reaches(element),
        TypeRef::Record(at, args) => {
            model.records[*at].fields.iter().any(|f| reaches(&f.ty)) || args.iter().any(reaches)
        }
        TypeRef::Param(_) => true,
        _ => false,
    }
}

/// The name in the schema of a declaration, which is its canonical name.
fn canonical(name: &FullName) -> String {
    if name.project.is_empty() {
        name.local.clone()
    } else {
        format!("{}@{}", name.local, name.project)
    }
}

/// A string as a literal of Rust.
fn literal(text: &str) -> String {
    format!("{:?}", text)
}

/// `&[a, b]`.
fn slice(items: impl IntoIterator<Item = String>) -> String {
    format!("&[{}]", items.into_iter().collect::<Vec<_>>().join(", "))
}

/// A type of the schema that is named, with its arguments.
fn named(name: &str, args: Vec<String>) -> String {
    format!("{}::Type::Named({}, {})", SCHEMA, literal(name), slice(args))
}

/// The names that a value may have for a declaration: those that the root project reads it by, the full name, which
/// the writer of a validation uses, and its name in the schema, which a `where` has.
fn read_names(read: &[String], name: &FullName) -> String {
    let mut all: Vec<String> = read.to_vec();
    for form in [name.to_string(), canonical(name)] {
        if !all.contains(&form) {
            all.push(form);
        }
    }
    slice(all.iter().map(|n| literal(n)))
}

impl Writer<'_> {
    /// A type as the schema has it, where `params` gives what each parameter is written as.
    fn schema_type(&self, ty: &TypeRef, params: &HashMap<&str, String>) -> String {
        let all = |args: &[TypeRef]| args.iter().map(|a| self.schema_type(a, params)).collect::<Vec<_>>();
        match ty {
            TypeRef::Nat => named("Nat", Vec::new()),
            TypeRef::Int => named("Int", Vec::new()),
            TypeRef::Float => named("Float", Vec::new()),
            TypeRef::String => named("String", Vec::new()),
            TypeRef::Temporal(temporal) => named(temporal.name(), Vec::new()),
            TypeRef::Regex => named("Regex", Vec::new()),
            TypeRef::Param(name) => params
                .get(name.as_str())
                .cloned()
                .unwrap_or_else(|| named(name, Vec::new())),
            TypeRef::Array(element) => format!("{}::Type::Array(&{})", SCHEMA, self.schema_type(element, params)),
            TypeRef::Enum(name, args) => named(&canonical(name), all(args)),
            TypeRef::Record(at, args) => {
                let record = &self.model.records[*at];
                let inner: HashMap<&str, String> = record.params.iter().map(String::as_str).zip(all(args)).collect();
                let fields = record
                    .fields
                    .iter()
                    .map(|f| format!("({}, {})", literal(&f.name), self.schema_type(&f.ty, &inner)));
                format!("{}::Type::Record({})", SCHEMA, slice(fields))
            }
        }
    }

    /// The expression of the whole `Schema`, a line for each enum, constructor and const.
    fn schema(&self) -> Vec<String> {
        let none = HashMap::new();
        let mut lines = vec![format!("{}::Schema {{", SCHEMA), "    enums: &[".to_string()];
        for decl in &self.model.enums {
            lines.push(format!("        {}::Enum {{", SCHEMA));
            lines.push(format!("            name: {},", literal(&canonical(&decl.name))));
            lines.push(format!("            written: {},", literal(&decl.name.local)));
            lines.push(format!(
                "            params: {},",
                slice(decl.params.iter().map(|p| literal(&p.name)))
            ));
            lines.push(format!(
                "            file: {},",
                literal(&self.model.files[decl.at.file])
            ));
            lines.push("            constructors: &[".to_string());
            for constructor in &decl.constructors {
                let body = match &constructor.body {
                    Body::None => format!("{}::Body::Unit", SCHEMA),
                    Body::Record(fields) => {
                        let fields = fields
                            .iter()
                            .map(|f| format!("({}, {})", literal(&f.name), self.schema_type(&f.ty, &none)));
                        format!("{}::Body::Record({})", SCHEMA, slice(fields))
                    }
                    Body::Tuple(parameters) => {
                        let parameters = parameters.iter().map(|p| {
                            let name = p.name.as_ref().map_or_else(
                                || "::std::option::Option::None".to_string(),
                                |n| format!("::std::option::Option::Some({})", literal(n)),
                            );
                            format!("({}, {})", name, self.schema_type(&p.ty, &none))
                        });
                        format!("{}::Body::Tuple({})", SCHEMA, slice(parameters))
                    }
                    Body::Array(element) => format!("{}::Body::Array({})", SCHEMA, self.schema_type(element, &none)),
                };
                let condition = match &constructor.condition {
                    None => "::std::option::Option::None".to_string(),
                    Some(condition) => format!(
                        "::std::option::Option::Some({}::Condition {{ text: {}, line: {}, col: {}, names: {} }})",
                        SCHEMA,
                        literal(&condition.text),
                        condition.pos.line,
                        condition.pos.col,
                        slice(condition.names.iter().map(|n| literal(&canonical(n))))
                    ),
                };
                lines.push(format!("                {}::Constructor {{", SCHEMA));
                lines.push(format!(
                    "                    name: {},",
                    literal(&canonical(&constructor.name))
                ));
                lines.push(format!(
                    "                    written: {},",
                    literal(&written(&constructor.name, &constructor.written))
                ));
                lines.push(format!(
                    "                    read: {},",
                    read_names(&constructor.read, &constructor.name)
                ));
                lines.push(format!("                    body: {},", body));
                lines.push(format!("                    condition: {},", condition));
                lines.push("                },".to_string());
            }
            lines.push("            ],".to_string());
            lines.push("        },".to_string());
        }
        lines.push("    ],".to_string());
        lines.push("    consts: &[".to_string());
        for constant in &self.model.consts {
            lines.push(format!(
                "        {}::Const {{ name: {}, read: {}, params: {}, ty: {}, value: {} }},",
                SCHEMA,
                literal(&canonical(&constant.name)),
                read_names(&constant.read, &constant.name),
                slice(constant.params.iter().map(|p| literal(&p.name))),
                self.schema_type(&constant.ty, &none),
                literal(&const_text(constant))
            ));
        }
        lines.push("    ],".to_string());
        lines.push(format!("    default_limit: {},", self.default_limit));
        lines.push("}".to_string());
        lines
    }

    /// `Codec::validate`, and if the run has a `where`, the schema and the trait that it needs, with the impls for the
    /// types that are not declared. They are at the root of the file.
    pub(super) fn validation(&self) -> Vec<String> {
        let mut lines = vec![String::new()];
        if self.conditional.is_none() {
            lines.extend(
                [
                    "impl self::Codec {",
                    "    /// Whether the value satisfies every `where` of its parts, which it does, since these types",
                    "    /// have none.",
                    "    pub fn validate<T>(&self, _value: &T) -> ::std::result::Result<(), @VIOLATION@>",
                    "    where",
                    "        Self: self::WriteValue<T>,",
                    "    {",
                    "        ::std::result::Result::Ok(())",
                    "    }",
                    "}",
                ]
                .map(|line| line.replace("@VIOLATION@", VIOLATION)),
            );
            return lines;
        }
        lines.push("/// The type of `T` as the schema of the `where` clauses has it.".to_string());
        lines.push("pub trait SchemaType<T> {".to_string());
        lines.push(format!("    const TYPE: {}::Type<'static>;", SCHEMA));
        lines.push("}".to_string());
        let adopted = self
            .adopted_basics
            .iter()
            .map(|(name, adoption)| (adoption.ty.path.as_str(), name.as_str()));
        let mut adopted: Vec<(&str, &str)> = adopted.filter(|(ty, _)| BASIC.iter().all(|b| b.0 != *ty)).collect();
        adopted.sort_by_key(|&(_, name)| name);
        for (ty, name) in BASIC.into_iter().chain(adopted) {
            lines.push(String::new());
            lines.push(format!("impl self::SchemaType<{}> for self::Codec {{", ty));
            lines.push(format!(
                "    const TYPE: {}::Type<'static> = {};",
                SCHEMA,
                named(name, Vec::new())
            ));
            lines.push("}".to_string());
        }
        for (ty, value) in [
            (
                "::std::vec::Vec<T>",
                "@SCHEMA@::Type::Array(&<Self as self::SchemaType<T>>::TYPE)",
            ),
            ("::std::boxed::Box<T>", "<Self as self::SchemaType<T>>::TYPE"),
        ] {
            lines.push(String::new());
            lines.push(format!(
                "impl<T> self::SchemaType<{}> for self::Codec where self::Codec: self::SchemaType<T> {{",
                ty
            ));
            lines.push(format!(
                "    const TYPE: {}::Type<'static> = {};",
                SCHEMA,
                value.replace("@SCHEMA@", SCHEMA)
            ));
            lines.push("}".to_string());
        }
        lines.push(String::new());
        lines.extend(
            [
                "impl self::Codec {",
                "    /// Whether the value satisfies every `where` of its parts, from the inside out. It stops at the",
                "    /// first that fails.",
                "    pub fn validate<T>(&self, value: &T) -> @RESULT@<(), @VIOLATION@>",
                "    where",
                "        Self: self::WriteValue<T> + self::SchemaType<T>,",
                "    {",
                "        // The names are written in full, which the schema reads whatever the project calls them.",
                "        let mut full = self::codec();",
                "        full.names = ::constructo_runtime::codec::Names::Full;",
                "        full.max_depth = self.max_depth;",
                "        let tree = <Self as self::WriteValue<T>>::write_value(&full, value, 0)?;",
                "        self::Codec::validate_tree(&tree, &<Self as self::SchemaType<T>>::TYPE, self.default_limit)",
                "    }",
                "",
                "    fn validate_tree(",
                "        tree: &@VALUE@,",
                "        ty: &@SCHEMA@::Type<'static>,",
                "        default_limit: usize,",
                "    ) -> @RESULT@<(), @VIOLATION@> {",
                "        ::std::thread_local! {",
                "            static VALIDATOR: ::std::cell::RefCell<",
                "                @RESULT@<@SCHEMA@::Validator, ::std::string::String>,",
                "            > = ::std::cell::RefCell::new(@SCHEMA@::Validator::new(&",
            ]
            .map(|line| {
                line.replace("@RESULT@", RESULT)
                    .replace("@VIOLATION@", VIOLATION)
                    .replace("@VALUE@", VALUE)
                    .replace("@SCHEMA@", SCHEMA)
            }),
        );
        lines.extend(
            self.schema()
                .into_iter()
                .map(|line| format!("                {}", line)),
        );
        lines.extend(
            [
                "            ));",
                "        }",
                "        VALIDATOR.with(|validator| match &mut *validator.borrow_mut() {",
                "            @RESULT@::Ok(validator) => {",
                "                validator.set_default_limit(default_limit);",
                "                validator.validate(tree, ty)",
                "            }",
                "            // A schema that was generated is always read, so this is only so as not to panic.",
                "            @RESULT@::Err(message) => {",
                "                @RESULT@::Err(::constructo_runtime::codec::Error::new(message.clone()).into())",
                "            }",
                "        })",
                "    }",
                "}",
            ]
            .map(|line| line.replace("@RESULT@", RESULT)),
        );
        lines
    }

    /// The impl of `SchemaType` for a type of an enum, which is `ty`, and whose impls are those of `target`. A
    /// parameter that the Rust type leaves out is not known, and no part of a value has it.
    pub(super) fn schema_impl(&self, at: usize, target: &Target, ty: &str, lines: &mut Vec<String>) {
        if self.conditional.is_none() {
            return;
        }
        let mut kept = target.params.iter();
        let args = self.names.kept[at]
            .iter()
            .map(|&keep| match keep.then(|| kept.next()).flatten() {
                Some(param) => format!("<Self as {}::SchemaType<{}>>::TYPE", target.up, param),
                None => named("?", Vec::new()),
            })
            .collect();
        let value = named(&canonical(&self.model.enums[at].name), args);
        self.schema_type_impl(target, ty, &value, lines);
    }

    /// The impl of `SchemaType` for a record type without a name.
    pub(super) fn record_schema_impl(&self, at: usize, target: &Target, lines: &mut Vec<String>) {
        if self.conditional.is_none() {
            return;
        }
        let record = &self.model.records[at];
        let mut kept = target.params.iter();
        let params: HashMap<&str, String> = record
            .params
            .iter()
            .zip(&self.names.kept_records[at])
            .map(|(name, &keep)| {
                let ty = match keep.then(|| kept.next()).flatten() {
                    Some(param) => format!("<Self as {}::SchemaType<{}>>::TYPE", target.up, param),
                    None => named("?", Vec::new()),
                };
                (name.as_str(), ty)
            })
            .collect();
        let fields = record
            .fields
            .iter()
            .map(|f| format!("({}, {})", literal(&f.name), self.schema_type(&f.ty, &params)));
        let value = format!("{}::Type::Record({})", SCHEMA, slice(fields));
        self.schema_type_impl(target, &target.ty, &value, lines);
    }

    fn schema_type_impl(&self, target: &Target, ty: &str, value: &str, lines: &mut Vec<String>) {
        let impl_of = Target {
            ty: ty.to_string(),
            params: target.params.clone(),
            shown: target.shown.clone(),
            up: target.up,
        };
        lines.push(String::new());
        lines.push(impl_of.header("SchemaType", &["SchemaType"]));
        lines.push(format!("    const TYPE: {}::Type<'static> = {};", SCHEMA, value));
        lines.push("}".to_string());
    }

    /// The `validate` method of the generated type `name` of the enum at `at`. For the struct of one of several
    /// constructors, `variant` is the variant of the enum that holds it.
    pub(super) fn validate_method(
        &self,
        at: usize,
        project: usize,
        name: &str,
        generics: &str,
        variant: Option<&str>,
        lines: &mut Vec<String>,
    ) {
        let up = self.up(project);
        let params = generic_list(
            self.names.params[at]
                .iter()
                .zip(&self.names.kept[at])
                .filter(|(_, &keep)| keep)
                .map(|(param, _)| param.clone()),
        );
        lines.push(String::new());
        lines.push(format!("impl{} self::{}{} {{", generics, name, generics));
        lines.push("    /// Whether the value satisfies every `where` of its parts, from the inside out.".to_string());
        lines.push(format!(
            "    pub fn validate(&self) -> {}<(), {}> {{",
            RESULT, VIOLATION
        ));
        if !self.conditional.as_ref().is_some_and(|may| may[at]) {
            lines.push(format!("        {}::Ok(())", RESULT));
            lines.push("    }".to_string());
            lines.push("}".to_string());
            return;
        }
        // The bounds are on the method and not on the type, so that only a program that calls it has to meet them.
        let (ty, value, cloned) = match variant {
            None => (format!("self::{}{}", name, generics), "self".to_string(), ""),
            Some(variant) => {
                let enum_name = &self.names.types[at];
                (
                    format!("self::{}{}", enum_name, params),
                    format!("&{}(::std::clone::Clone::clone(self))", variant),
                    ", Self: ::std::clone::Clone",
                )
            }
        };
        let signature = lines.len() - 1;
        lines[signature] = format!("    pub fn validate(&self) -> {}<(), {}>", RESULT, VIOLATION);
        lines.push("    where".to_string());
        lines.push(format!(
            "        {up}::Codec: {up}::WriteValue<{ty}> + {up}::SchemaType<{ty}>{cloned},"
        ));
        lines.push("    {".to_string());
        lines.push(format!("        {}::codec().validate({})", up, value));
        lines.push("    }".to_string());
        lines.push("}".to_string());
    }
}
