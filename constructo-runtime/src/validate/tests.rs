use super::*;
use crate::parser::parse_values;

const NAT: Type = Type::Named("Nat", &[]);
const FLOAT: Type = Type::Named("Float", &[]);

fn condition<'a>(text: &'a str, names: &'a [&'a str]) -> Option<Condition<'a>> {
    Some(Condition { text, names })
}

/// Validates the value of the text as a `ty`, and gives the violation as it is shown.
fn validate(schema: &Schema, ty: Type, text: &str) -> Option<String> {
    let value = parse_values(text).expect("the value parses").remove(0);
    let mut validator = Validator::new(schema).expect("the schema is read");
    validator.validate(&value, &ty).err().map(|v| v.to_string())
}

/// `enum Span = Span(lo: Nat, hi?: Nat) where lo < hi;` and
/// `enum Doc = Doc { spans?: [Span], last?: Span };` in the project `p`. `check` refuses the second, as
/// the default of `last` fails, and a schema holds what it is given.
fn spans<T>(with: impl FnOnce(&Schema) -> T) -> T {
    let span = Type::Named("Span@p", &[]);
    let spans = Type::Array(&span);
    let parameters = [(Some("lo"), false, NAT), (Some("hi"), true, NAT)];
    let fields = [("spans", true, spans), ("last", true, span)];
    let span_constructors = [Constructor {
        name: "Span@p",
        written: "Span",
        read: &["Span", "p::Span"],
        body: Body::Tuple(&parameters),
        condition: condition("lo < hi", &[]),
    }];
    let doc_constructors = [Constructor {
        name: "Doc@p",
        written: "Doc",
        read: &["Doc"],
        body: Body::Record(&fields),
        condition: None,
    }];
    let enums = [
        Enum {
            name: "Span@p",
            written: "Span",
            params: &[],
            constructors: &span_constructors,
        },
        Enum {
            name: "Doc@p",
            written: "Doc",
            params: &[],
            constructors: &doc_constructors,
        },
    ];
    with(&Schema {
        enums: &enums,
        consts: &[],
        default_limit: 100,
    })
}

#[test]
fn a_failure_has_the_message_of_check_and_the_path_to_the_value() {
    spans(|schema| {
        let doc = Type::Named("Doc@p", &[]);
        assert_eq!(
            validate(schema, doc, "Doc { spans: [Span(1, 2)], last: Span(1, 2) };"),
            None
        );
        assert_eq!(
            validate(
                schema,
                doc,
                "Doc { spans: [Span(1, 2), p::Span(9, 1)], last: Span(1, 2) };"
            )
            .as_deref(),
            Some("spans[1]: Span fails its where clause: lo < hi, with lo = 9, hi = 1")
        );
        let value = parse_values("Span(2, 1);").expect("the value parses").remove(0);
        let violation = Validator::new(schema)
            .expect("the schema is read")
            .validate(&value, &Type::Named("Span@p", &[]))
            .expect_err("the value fails");
        assert_eq!(violation.path(), "");
    });
}

#[test]
fn a_default_that_fails_is_noted() {
    spans(|schema| {
        let shown = validate(schema, Type::Named("Doc@p", &[]), "Doc { spans: [], last: Span(3) };");
        assert!(shown
            .expect("the value fails")
            .starts_with("last: Span fails its where clause: lo < hi"));
    });
}

#[test]
fn an_optional_part_that_is_left_out_has_its_default_validated() {
    spans(|schema| {
        let doc = Type::Named("Doc@p", &[]);
        assert_eq!(validate(schema, doc, "Doc { last: Span(1, 2) };"), None);
        let shown = validate(schema, doc, "Doc { spans: [] };").expect("the default of last fails");
        assert!(
            shown.starts_with("last: Span fails its where clause: lo < hi"),
            "{shown}"
        );
        let shown = validate(schema, doc, "Doc { last: Span(hi: 2) };").expect("lo is not optional");
        assert!(shown.contains("Missing argument lo in Span"), "{shown}");
    });
}

/// `const half = 0.5;` and `enum Box<T> = Box(of: T, rest: [T]) where rest.iter().all(|x| x == of);`, and
/// `enum Part = Part(x: Float) where x > half;`.
#[test]
fn types_are_those_of_the_value_and_consts_are_seen_into() {
    let of = Type::Named("T", &[]);
    let rest = Type::Array(&of);
    let boxed = [(Some("of"), false, of), (Some("rest"), false, rest)];
    let part = [(Some("x"), false, FLOAT)];
    let box_constructors = [Constructor {
        name: "Box",
        written: "Box",
        read: &["Box"],
        body: Body::Tuple(&boxed),
        condition: condition("rest.iter().all(|x| x == of)", &[]),
    }];
    let part_constructors = [Constructor {
        name: "Part",
        written: "Part",
        read: &["Part"],
        body: Body::Tuple(&part),
        condition: condition("x > half", &["half"]),
    }];
    let enums = [
        Enum {
            name: "Box",
            written: "Box",
            params: &["T"],
            constructors: &box_constructors,
        },
        Enum {
            name: "Part",
            written: "Part",
            params: &[],
            constructors: &part_constructors,
        },
    ];
    let consts = [Const {
        name: "half",
        read: &["half"],
        params: &[],
        ty: FLOAT,
        value: "0.5",
    }];
    let schema = Schema {
        enums: &enums,
        consts: &consts,
        default_limit: 100,
    };
    let floats = Type::Named("Box", &[FLOAT]);
    assert_eq!(validate(&schema, floats, "Box(1.0, [1]);"), None);
    assert!(validate(&schema, floats, "Box(1.0, [2]);").is_some());
    let part = Type::Named("Part", &[]);
    assert_eq!(validate(&schema, part, "Part(1);"), None);
    let shown = validate(&schema, part, "Part(half);").expect("half is not above itself");
    assert!(shown.starts_with("Part fails its where clause: x > half"), "{}", shown);
}

#[test]
fn a_schema_without_a_where_accepts_every_value() {
    let schema = Schema {
        enums: &[],
        consts: &[],
        default_limit: 100,
    };
    assert_eq!(validate(&schema, NAT, "Anything(1);"), None);
}

#[test]
fn a_name_that_a_closure_binds_is_not_shown_as_the_field() {
    let values = Type::Array(&NAT);
    let fields = [("n", false, NAT), ("xs", false, values)];
    let constructors = [Constructor {
        name: "P",
        written: "P",
        read: &["P"],
        body: Body::Record(&fields),
        condition: condition("xs.iter().all(|n| n > 0)", &[]),
    }];
    let enums = [Enum {
        name: "P",
        written: "P",
        params: &[],
        constructors: &constructors,
    }];
    let schema = Schema {
        enums: &enums,
        consts: &[],
        default_limit: 100,
    };
    let shown = validate(&schema, Type::Named("P", &[]), "P { n: 7, xs: [1, 0] };").expect("the value fails");
    assert!(shown.ends_with("with xs = [1, 0]"), "{shown}");
}
