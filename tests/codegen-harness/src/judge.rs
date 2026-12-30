//! Holds the validation of the code that is generated for `syntax/examples/codegen/checked` to `constructo check`.
//! Each value of `validate` is built in Rust, and each value of the readers is a text, and in both the generated code
//! and `check` have to agree, with the same message.

use crate::checked::{
    self, a_b, example_ids::Id, Circle, Doc, Link, Node, Plain, Polygon, Same, Server, Shape, Span, Tree,
};
use crate::{unchecked, Harness};

fn span(lo: u64, hi: u64) -> Span {
    Span { lo, hi }
}

/// A codec of the schema reads the value of a text as a `T` or refuses it as `check` does.
fn reading<T>(text: &str) -> Option<constructo_runtime::codec::Error>
where
    checked::Codec: checked::ReadValue<T> + checked::SchemaType<T>,
{
    checked::codec().read::<T>(text).err()
}

fn node(left: Tree, value: u64, right: Tree) -> Tree {
    Tree::Node(Node {
        left: Box::new(left),
        value,
        right: Box::new(right),
    })
}

fn doc() -> Doc {
    Doc {
        owner: Id {
            code: "AB12".to_string(),
        },
        spans: vec![span(1, 2), span(3, 4)],
        shape: Some(Shape::Polygon(Polygon(vec![span(1, 2), span(2, 3)]))),
        same: Same {
            of: 1.5,
            rest: vec![1.5, 1.5],
        },
        pair: a_b { a: 1, b: span(5, 6) },
    }
}

impl Harness {
    /// Passes if `validate` and `check` accept the value, or both refuse it in the same words, and if it is accepted
    /// as `valid` says.
    fn judged<T>(&self, name: &str, valid: bool, value: &T)
    where
        checked::Codec: checked::WriteValue<T> + checked::SchemaType<T>,
    {
        let name = format!("validate agrees with check: {}", name);
        let codec = checked::codec();
        let text = match codec.write(value) {
            Ok(text) => text,
            Err(e) => return self.fail(&name, &format!("writing: {}", e)),
        };
        let file = self.file("judged.values", &text);
        let project = self.path("codegen/checked/app");
        let by_check = self.constructo(&["check", "--dev", &format!("--project={}", project), &file]);
        match (codec.validate(value), by_check) {
            (Ok(()), Ok(_)) => self.expect(&name, valid, || "both accept it".to_string()),
            (Err(violation), Err(error)) => {
                // Unlike `check`, it does not say where the `where` is.
                let same = error.contains(violation.message()) && violation.note().is_none_or(|n| error.contains(n));
                self.expect(&name, !valid && same, || {
                    format!("validate: {}; check: {}", violation, error)
                });
            }
            (ours, theirs) => self.fail(&name, &format!("validate: {:?}; check: {:?}", ours, theirs)),
        }
    }

    /// Passes if reading the text as a `T` and checking it agree, and if it is accepted as `valid` says.
    fn read_as<T>(&self, name: &str, valid: bool, text: &str)
    where
        checked::Codec: checked::ReadValue<T> + checked::SchemaType<T>,
    {
        let name = format!("reading agrees with check: {}", name);
        let file = self.file("read.values", text);
        let project = self.path("codegen/checked/app");
        let by_check = self.constructo(&["check", "--dev", &format!("--project={}", project), &file]);
        match (reading::<T>(text), by_check) {
            (None, Ok(_)) => self.expect(&name, valid, || "both accept it".to_string()),
            (Some(ours), Err(error)) => {
                // `check` says where the value is, naming the file as it was given it, then where the `where` is, which the
                // generated code does not say.
                let at = ours.pos().map(|pos| format!(", line {}, col {})", pos.line, pos.col));
                let same = error.contains(ours.message())
                    && at.is_some_and(|at| error.contains(&at))
                    && ours.note().is_none_or(|n| error.contains(n));
                self.expect(&name, !valid && same, || format!("reading: {}; check: {}", ours, error));
            }
            (ours, theirs) => self.fail(&name, &format!("reading: {:?}; check: {:?}", ours, theirs)),
        }
    }

    fn read_judged(&self) {
        self.read_as::<Span>("a span", true, "Span(1, 2);");
        self.read_as::<Span>("a span that is backwards", false, "Span(5, 1);");
        self.read_as::<Span>("a default that is valid", true, "Span(hi: 3);");
        self.read_as::<Span>("a default that fails", false, "Span(3);");
        self.read_as::<Shape>("a number that widens", true, "Circle { radius: 1 };");
        self.read_as::<Shape>("a const in a value", false, "Circle { radius: low };");
        self.read_as::<Same<Option<u64>>>("a const of the prelude", true, "Same(null, [None]);");
        self.read_as::<Same<bool>>("a generic type", false, "Same(true, [false]);");
        self.read_as::<Tree>("a tree with a zero", false, "Node(Node(Leaf, 0, Leaf), 1, Leaf);");
        self.read_as::<Doc>(
            "a value inside a document",
            false,
            "Doc {\n  owner: ids::Id(\"AB1\"),\n  spans: [Span(1, 2), Span(2, 2)],\n  shape: null,\n  \
             same: Same(1.0, []),\n  pair: { a: 0, b: Span(1, 2) }\n};",
        );

        self.optional_parts();

        let codec = checked::codec();
        let shown = |error: Option<constructo_runtime::codec::Error>| {
            error.map_or_else(|| "accepted".to_string(), |e| e.to_string())
        };
        let refusal = shown(codec.read::<Vec<Span>>("[Span(1, 2), Span(2, 1)];").err());
        self.expect(
            "reading gives the path to the value that fails",
            refusal == "[1]: Span fails its where clause: lo < hi, with lo = 2, hi = 1 (line 1, col 14)",
            || refusal.clone(),
        );
        let refusal = shown(codec.read_all::<Span>("Span(1, 2);\nSpan(2, 1);\n").err());
        self.expect(
            "read_all validates each value",
            refusal.contains("(line 2, col 1)"),
            || refusal.clone(),
        );
        let mut reader = codec.reader("Span(1, 2); Span(2, 1); Span(3, 4);".as_bytes());
        let outcomes: Vec<bool> = (0..3).map(|_| reader.read::<Span>().is_ok()).collect();
        self.expect(
            "a stream reader validates each value, and reads on",
            outcomes == [true, false, true],
            || format!("{:?}", outcomes),
        );
        let mut small = checked::codec();
        small.set_default_limit(0);
        self.expect(
            "validation has the codec's limit on defaults",
            small.read::<Span>("Span(hi: 3);").is_err() && codec.read::<Span>("Span(hi: 3);").is_ok(),
            || "the limit made no difference".to_string(),
        );
    }

    /// Which parts can be left out of a constructor, and the error for each that cannot.
    fn optional_parts(&self) {
        let server = [
            (
                "every optional field left out",
                true,
                r#"Server { host: "a", window: Span(1, 2) };"#,
            ),
            (
                "every field given, in another order",
                true,
                r#"Server { backup: null, tags: ["x"], window: Span(1, 2), port: 80, host: "a" };"#,
            ),
            (
                "a mandatory field left out",
                false,
                r#"Server { host: "a", port: 80 };"#,
            ),
            ("both mandatory fields left out", false, "Server { port: 80 };"),
            (
                "a mandatory field left out of a value inside",
                false,
                "Server {\n  host: \"a\", window: Span(1, 2),\n  backup: Some(Server { host: \"b\" })\n};",
            ),
            (
                "an unknown field with an optional one left out",
                false,
                r#"Server { host: "a", window: Span(1, 2), name: "b" };"#,
            ),
            ("an optional field given twice", false, "Server { port: 1, port: 2 };"),
            (
                "an optional field of the wrong type",
                false,
                r#"Server { host: "a", window: Span(1, 2), port: "b" };"#,
            ),
            (
                "an optional field that fails the where",
                false,
                r#"Server { host: "a", window: Span(1, 2), port: 8080 };"#,
            ),
        ];
        for (name, valid, text) in server {
            self.read_as::<Server>(name, valid, text);
        }
        let link = [
            ("every optional argument left out", true, "Link(1, 2);"),
            (
                "arguments given by name",
                true,
                "Link(1, during: Leaf, to: 3, from: 2);",
            ),
            ("a mandatory argument left out", false, "Link(1, to: 3);"),
            ("an unnamed argument left out", false, "Link(from: 2);"),
            ("too many arguments", false, "Link(1, 2, 3, Leaf, 5);"),
            ("an argument given twice", false, "Link(1, 2, from: 2);"),
            ("an unknown argument", false, "Link(1, 2, until: 3);"),
        ];
        for (name, valid, text) in link {
            self.read_as::<Link>(name, valid, text);
        }

        let read = checked::codec().read::<Server>(r#"Server { host: "a", window: Span(1, 2) };"#);
        let expected = Server {
            host: "a".to_string(),
            port: 0,
            window: span(1, 2),
            tags: Vec::new(),
            backup: None,
        };
        self.expect(
            "a field that is left out has the default of its type",
            matches!(&read, Ok(server) if format!("{:?}", server) == format!("{:?}", expected)),
            || format!("{:?}", read),
        );
    }

    /// With `--no-validate` the readers accept what a `where` refuses, and `validate` still refuses it.
    fn not_validated(&self) {
        let read = unchecked::codec().read::<unchecked::Span>("Span(5, 1);");
        self.expect(
            "a reader made with --no-validate does not check a where",
            read.as_ref().is_ok_and(|span| span.validate().is_err()),
            || format!("{:?}", read),
        );
    }

    pub fn judge(&self) {
        self.not_validated();
        self.read_judged();
        self.judged("a document that is valid", true, &doc());
        self.judged(
            "a tree that is valid",
            true,
            &node(Tree::Leaf, 1, node(Tree::Leaf, 2, Tree::Leaf)),
        );
        self.judged("a dot", true, &Shape::Dot);
        self.judged("a span that is backwards", false, &span(5, 1));
        self.judged("a span beyond a const", false, &span(5, 101));
        self.judged(
            "a float against a const",
            false,
            &Shape::Circle(Circle { radius: 0.25 }),
        );
        self.judged(
            "an array constructor",
            false,
            &Shape::Polygon(Polygon(vec![span(1, 2)])),
        );
        self.judged(
            "a generic type",
            false,
            &Same {
                of: 1.0_f64,
                rest: vec![2.0],
            },
        );
        self.judged(
            "a where inside a generic type",
            false,
            &Same {
                of: span(2, 1),
                rest: Vec::new(),
            },
        );
        self.judged(
            "a tree with a zero",
            false,
            &node(node(Tree::Leaf, 0, Tree::Leaf), 1, Tree::Leaf),
        );
        let same = node(Tree::Leaf, 1, Tree::Leaf);
        self.judged("the second part of a clause", false, &node(same.clone(), 1, same));
        let mut wrong = doc();
        wrong.owner = Id { code: "ab".to_string() };
        self.judged("a regex in another project", false, &wrong);
        let mut wrong = doc();
        wrong.pair.b = span(6, 5);
        self.judged("a where inside a record", false, &wrong);

        let shown = |outcome: Result<(), constructo_runtime::validate::Violation>| {
            outcome.err().map_or_else(|| "accepted".to_string(), |v| v.to_string())
        };
        let mut wrong = doc();
        wrong.spans[1] = span(4, 3);
        let refusal = shown(wrong.validate());
        self.expect(
            "validate gives the path to the value that fails",
            refusal.starts_with("spans[1]: Span fails its where clause: lo < hi"),
            || refusal.clone(),
        );
        self.expect(
            "validate is on the struct of a type and of a constructor",
            span(1, 2).validate().is_ok()
                && span(2, 1).validate().is_err()
                && Circle { radius: 0.0 }.validate().is_err()
                && Plain(0).validate().is_ok(),
            || "a method answered otherwise".to_string(),
        );
        let refusal = shown(checked::codec().validate(&vec![span(1, 2), span(2, 1)]));
        self.expect(
            "validate takes a value of any type of the codec",
            refusal.starts_with("[1]: Span fails"),
            || refusal.clone(),
        );
        let refusal = shown(Circle { radius: f64::NAN }.validate());
        self.expect(
            "validate refuses a value that cannot be written",
            refusal.contains("The Float NaN cannot be written"),
            || refusal.clone(),
        );
    }
}
