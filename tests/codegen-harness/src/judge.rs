//! Holds `validate` of the code that is generated for `syntax/examples/codegen/checked` to `constructo check`: each
//! value is built in Rust, validated, and then written and checked, and the two have to agree, with the same message.

use crate::checked::{self, a_b, example_ids::Id, Circle, Doc, Node, Plain, Polygon, Same, Shape, Span, Tree};
use crate::Harness;

fn span(lo: u64, hi: u64) -> Span {
    Span { lo, hi }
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
                // The note names the types file as each was given it, so only the place in the file is compared.
                let place = violation
                    .condition()
                    .map(|(_, pos)| format!("line {}, col {}", pos.line, pos.col));
                let same = error.contains(violation.message()) && place.is_some_and(|p| error.contains(&p));
                self.expect(&name, !valid && same, || {
                    format!("validate: {}; check: {}", violation, error)
                });
            }
            (ours, theirs) => self.fail(&name, &format!("validate: {:?}; check: {:?}", ours, theirs)),
        }
    }

    pub fn judge(&self) {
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
