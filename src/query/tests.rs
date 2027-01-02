//! The examples of the query task, which drive the implementation. Each runs a query over the values of a text and
//! compares what is written, one compact value to a line, or the error.

use super::syntax::ADVERBS;
use super::*;
use crate::values_text::render;

/// Runs a query over the values in `input`, and gives the output with each value compacted and on a line, or the
/// first error with what was written before it.
fn query(input: &str, text: &str) -> Result<String, String> {
    query_files(&[("in.values", input)], text)
}

/// As `query`, over the values of several files, each with its name.
fn query_files(inputs: &[(&str, &str)], text: &str) -> Result<String, String> {
    let expr = prepare(text, false).map_err(|d| format!("before any value: {}", d))?;
    let sources: Vec<Box<dyn FnOnce() -> Result<Source, String>>> = inputs
        .iter()
        .map(|(name, input)| {
            let (name, text) = (name.to_string(), input.to_string());
            let source: Box<dyn FnOnce() -> Result<Source, String>> = Box::new(move || Ok(Source { name, text }));
            source
        })
        .collect();
    let stream = stream_of(sources.into_iter(), Experimental::default());
    let mut written = String::new();
    let result = run(&expr, stream, &mut |v| {
        written.push_str(&render(v, true));
        Ok(())
    });
    match result {
        Ok(()) => Ok(written.trim_end().replace(";\n", "; ")),
        Err(RunError::Failed(Failure::Error(d))) => Err(format!("{}after: {}", d, written.replace(";\n", "; "))),
        Err(RunError::Failed(Failure::Input(m))) => Err(m),
        Err(RunError::Write(e)) => Err(e.to_string()),
        Err(RunError::Query(d)) => Err(format!("before any value: {}", d)),
    }
}

fn ok(input: &str, text: &str) -> String {
    query(input, text).unwrap_or_else(|e| panic!("{} failed: {}", text, e))
}

fn err(input: &str, text: &str) -> String {
    match query(input, text) {
        Ok(out) => panic!("{} gave {}", text, out),
        Err(e) => e,
    }
}

// Extraction.

#[test]
fn e01_pass_the_input_through() {
    assert_eq!(ok(r#"1; "a"; Quit;"#, "#values"), r#"1; "a"; Quit;"#);
}

#[test]
fn e02_delete_the_whole_input() {
    assert_eq!(ok("1; 2; 3;", "#values.take(0)"), "");
}

#[test]
fn e03_the_first_item() {
    assert_eq!(ok("10; 20; 30;", "#values.take(1)"), "10;");
    assert_eq!(ok("10; 20; 30;", "#values.next()"), "Some(10);");
    assert_eq!(ok("", "#values.take(1)"), "");
    assert_eq!(ok("", "#values.next()"), "None;");
}

#[test]
fn e04_the_third_item() {
    assert_eq!(ok("10; 20; 30;", "#values.skip(2).take(1)"), "30;");
    assert_eq!(ok("10; 20; 30;", "#values.nth(2)"), "Some(30);");
    assert_eq!(ok("10; 20;", "#values.skip(2).take(1)"), "");
    assert_eq!(ok("10; 20;", "#values.nth(2)"), "None;");
}

#[test]
fn e05_a_field_of_records() {
    assert_eq!(ok("{ x: 1, y: 2 }; { x: 3, y: 4 };", "#values.map(|r| r.x)"), "1; 3;");
}

#[test]
fn e06_a_pair_of_fields() {
    assert_eq!(
        ok(
            "{ x: 1, y: 2, z: 9 }; { x: 3, y: 4, z: 9 };",
            "#values.map(|r| { x: r.x, y: r.y })"
        ),
        "{ x: 1, y: 2 }; { x: 3, y: 4 };"
    );
}

const ARRAYS: &str = "[1, 2]; []; [5, 6, 7];";

#[test]
fn e07_lengths_of_arrays() {
    assert_eq!(ok(ARRAYS, "#values.map(|a| a.len())"), "2; 0; 3;");
}

#[test]
fn e08_first_elements() {
    let e = err(ARRAYS, "#values.map(|a| a[0])");
    assert!(
        e.contains("out of range") && e.contains("(in.values, line 1, col 9)") && e.ends_with("after: 1; "),
        "{}",
        e
    );
    assert_eq!(ok(ARRAYS, "#values.filter_map(|a| a.first())"), "1; 5;");
}

#[test]
fn e09_third_elements() {
    assert_eq!(ok(ARRAYS, "#values.filter_map(|a| a.get(2))"), "7;");
}

const PAIRS: &str = "[Pair { left: true, right: false }, Pair { left: false, right: true }]; [];";

#[test]
fn e10_fields_from_arrays_of_records() {
    assert_eq!(
        ok(PAIRS, "#values.flat_map(|ps| ps.iter().map(|p| p.right))"),
        "false; true;"
    );
    assert_eq!(
        ok(PAIRS, "#values.map(|ps| ps.iter().map(|p| p.right).collect())"),
        "[false, true]; [];"
    );
}

const RECORDS: &str = "[Record(true, right: false), Record(false, false)];";

#[test]
fn e11_positional_and_named_arguments() {
    assert_eq!(
        ok(RECORDS, "#values.flat_map(|rs| rs.iter().map(|r| r.0))"),
        "true; false;"
    );
    let e = err(RECORDS, "#values.flat_map(|rs| rs.iter().map(|r| r.right))");
    assert!(
        e.contains("supply the types") && e.contains("line 1, col 30") && e.ends_with("after: false; "),
        "{}",
        e
    );
}

// Patterns and constructors.

const MOVES: &str = "Move { x: 1, y: 2 }; Quit; Move { x: 3, y: 4 };";

#[test]
fn e12_filter_match_skips_other_constructors() {
    assert_eq!(ok(MOVES, "#values.filter_match(|Move { x, .. }| x)"), "1; 3;");
}

#[test]
fn e13_field_shorthand_after_a_constructor_name() {
    assert_eq!(
        ok(MOVES, "#values.filter_match(|Move { x, y, .. }| Point { x, y })"),
        "Point { x: 1, y: 2 }; Point { x: 3, y: 4 };"
    );
    let e = err(MOVES, "#values.filter_match(|Move { x, .. }| { x })");
    assert!(
        e.starts_with("before any value") && e.contains("write x for the value, or { x: x }"),
        "{}",
        e
    );
}

#[test]
fn e14_matches() {
    assert_eq!(ok(MOVES, "#values.filter(|v| matches!(v, Quit)).count()"), "1;");
}

#[test]
fn e15_a_refutable_pattern_in_map_is_refused() {
    let e = err(MOVES, "#values.map(|Move { x, .. }| x)");
    assert!(
        e.starts_with("before any value") && e.contains("must always match"),
        "{}",
        e
    );
}

#[test]
fn e16_untyped_names_match_by_exact_text() {
    assert_eq!(
        ok(
            "shapes::Circle { r: 1.0 }; Circle { r: 2.0 };",
            "#values.filter_match(|Circle { r }| r)"
        ),
        "2.0;"
    );
}

// Numbers.

#[test]
fn e17_a_literal_adapts() {
    assert_eq!(
        ok("{ y: 1.5 }; { y: -2.0 };", "#values.filter(|m| m.y > 0.0).count()"),
        "1;"
    );
}

#[test]
fn e18_mixed_kinds_need_a_cast() {
    let e = err("{ y: 1.5 }; { y: 5 };", "#values.filter(|m| m.y > 0.0).count()");
    assert!(
        e.contains("5 is a Nat") && e.contains("`as Float`") && e.contains("line 1, col 18"),
        "{}",
        e
    );
}

#[test]
fn e19_the_cast_works_on_every_spelling() {
    assert_eq!(
        ok(
            "{ y: 1.5 }; { y: 5 };",
            "#values.filter(|m| m.y as Float > 0.0).count()"
        ),
        "2;"
    );
}

#[test]
fn e21_a_narrowing_cast_that_changes_the_number() {
    let e = err("-1;", "#values.map(|n| n as Nat)");
    assert!(
        e.contains("negative") && e.contains("(in.values, line 1, col 1)"),
        "{}",
        e
    );
    assert_eq!(ok("5.0; +5;", "#values.map(|n| n as Nat)"), "5; 5;");
}

#[test]
fn e22_to_e28_arithmetic() {
    assert_eq!(ok("{ port: 8080 };", "#values.map(|c| c.port + 1)"), "8081;");
    assert!(err("3;", "#values.map(|n| n - 5)").contains("below zero"));
    assert_eq!(ok("3;", "#values.map(|n| n as Int - 5)"), "-2;");
    assert_eq!(
        ok("18446744073709551615;", "#values.map(|n| n + 1)"),
        "18446744073709551616;"
    );
    assert_eq!(ok("7;", "#values.map(|n| n / 2)"), "3;");
    assert_eq!(ok("7;", "#values.map(|n| n % 2)"), "1;");
    assert_eq!(ok("0.1;", "#values.map(|x| x + 0.2)"), "0.30000000000000004;");
    assert_eq!(ok("1.5;", "#values.map(|x| x * 2.0)"), "3.0;");
}

#[test]
fn e29_untouched_literals_keep_their_text() {
    assert_eq!(ok("{ a: 1.50, b: +5 };", "#values.map(|r| r)"), "{ a: 1.50, b: +5 };");
}

// Transformation.

#[test]
fn e30_e31_struct_update() {
    assert_eq!(
        ok(
            r#"Config { name: "h", port: 80 };"#,
            "#values.map(|c| Config { port: 8080, ..c })"
        ),
        r#"Config { name: "h", port: 8080 };"#
    );
    assert_eq!(
        ok("{ a: 1, b: 2 };", "#values.map(|r| { b: 3, ..r })"),
        "{ a: 1, b: 3 };"
    );
}

#[test]
fn e32_to_e36_update() {
    assert_eq!(
        ok(
            r#"{ server: { tls: { port: 1 }, host: "x" } };"#,
            "#values.map(|c| c.update(|c| c.server.tls.port = 443))"
        ),
        r#"{ server: { tls: { port: 443 }, host: "x" } };"#
    );
    assert_eq!(
        ok(
            "{ a: 1, b: { c: 2 } };",
            "#values.map(|v| v.update(|v| v.a = 10).update(|v| v.b.c = 20))"
        ),
        "{ a: 10, b: { c: 20 } };"
    );
    assert_eq!(
        ok("{ count: 4 };", "#values.map(|v| v.update(|v| v.count += 1))"),
        "{ count: 5 };"
    );
    assert_eq!(
        ok("{ items: [1, 2, 3] };", "#values.map(|v| v.update(|v| v.items[1] = 9))"),
        "{ items: [1, 9, 3] };"
    );
    let e = err("{ a: 1 };", "#values.map(|v| v.update(|v| v.z = 1))");
    assert!(
        e.contains("no field z") && e.contains("(in.values, line 1, col 1)"),
        "{}",
        e
    );
}

#[test]
fn e38_e39_collect() {
    assert_eq!(
        ok("[1, 5, 2, 8];", "#values.map(|a| a.iter().filter(|n| n > 3).collect())"),
        "[5, 8];"
    );
    assert_eq!(ok("1; 2; 3;", "#values.collect()"), "[1, 2, 3];");
}

// The settled questions.

#[test]
fn branches_must_have_a_common_type() {
    let e = err(
        "{ ok: true };",
        r#"#values.map(|v| if v.ok then 1 else "failed" endif)"#,
    );
    assert!(
        e.starts_with("before any value") && e.contains("no common type"),
        "{}",
        e
    );
    // What comes from the data is checked as it arrives.
    assert_eq!(
        ok(
            r#"{ ok: false, x: "a" };"#,
            r#"#values.map(|v| if v.ok then v.x else "failed" endif)"#
        ),
        r#""failed";"#
    );
    let e = err(
        "{ ok: true, x: 1 };",
        r#"#values.map(|v| if v.ok then v.x else "failed" endif)"#,
    );
    assert!(e.contains("no common type"), "{}", e);
}

#[test]
fn collect_needs_a_common_type() {
    let e = err(r#"1; "a";"#, "#values.collect()");
    assert!(e.contains("common type") && e.contains("line 1, col 4"), "{}", e);
    assert_eq!(ok(r#"1; "a"; Quit;"#, "#values.count()"), "3;");
}

#[test]
fn if_in_both_forms_and_match() {
    assert_eq!(
        ok(
            "1; 5;",
            "#values.map(|n| if n > 3 then { big: n } else { big: 0 } endif)"
        ),
        "{ big: 0 }; { big: 5 };"
    );
    assert_eq!(ok("1; 5;", "#values.map(|n| if n > 3 { n } else { 0 })"), "0; 5;");
    assert_eq!(
        ok(
            "Circle { r: 2.0 }; Rect { w: 2.0, h: 3.0 }; Quit;",
            "#values.map(|s| match s with Circle { r } => r * r, Rect { w, h } => w * h, _ => 0.0, endmatch)"
        ),
        "4.0; 6.0; 0.0;"
    );
    let e = err("Quit;", "#values.map(|s| match s { Circle { r } => r })");
    assert!(e.contains("No arm"), "{}", e);
}

#[test]
fn len_of_a_string_is_refused_before_any_value_when_the_types_know_it() {
    let types = "enum Account = Login { password: String };";
    let named = "Strings have no len(); use char_count() for characters or byte_len() for bytes";
    let e = typed_err(
        types,
        "Login { password: \"secret\" };",
        "#values.filter_match(|Login { password }| password.len())",
    );
    assert!(e.starts_with("before any value") && e.contains(named), "{}", e);
    let walk = "#values.filter_match(|Login { password }| password.char_count())";
    assert_eq!(typed_ok(types, "Login { password: \"sécret\" };", walk), "6;");
    let walk = "#values.filter_match(|Login { password }| password.byte_len())";
    assert_eq!(typed_ok(types, "Login { password: \"sécret\" };", walk), "7;");
    // The type is kept through an `Option`, and through `if` and `match` when every branch has it. With `take(0)` the
    // closure never runs, so only the check before any value can refuse these.
    let types = "enum Account = Login { password: Option<String>, names: [String], nick: String, alias: String };";
    let value = "Login { password: Some(\"a\"), names: [\"a\"], nick: \"n\", alias: \"m\" };";
    for body in [
        "password.unwrap_or(\"\").len()",
        "names.first().unwrap_or(\"\").len()",
        "names.get(0).unwrap_or(\"\").len()",
        "names.iter().next().unwrap_or(\"\").len()",
        "(if true then nick else alias endif).len()",
        "(match 1 with 1 => nick, _ => alias endmatch).len()",
    ] {
        let query = format!(
            "#values.filter_match(|Login {{ password, names, nick, alias }}| {}).take(0)",
            body
        );
        let e = typed_err(types, value, &query);
        assert!(
            e.starts_with("before any value") && e.contains(named),
            "{}: {}",
            body,
            e
        );
    }
    // `unwrap_or` gives its fallback as it is, so a fallback that is not a String leaves the result open, and the
    // fallback is counted if the Option is empty. A fallback that is not known to be a String does the same.
    let empty = "Login { password: None, names: [\"a\", \"b\"], nick: \"n\", alias: \"m\" };";
    let fallback = "#values.filter_match(|Login { password, names, .. }| password.unwrap_or(names).len())";
    assert_eq!(typed_ok(types, empty, fallback), "2;");
    let first = "#values.filter_match(|Login { names, .. }| names.first().unwrap_or(names).len())";
    let none = "Login { password: None, names: [], nick: \"n\", alias: \"m\" };";
    assert_eq!(typed_ok(types, none, first), "0;");
    let unknown = "#values.filter_match(|Login { password, names, .. }| password.unwrap_or(names.len() + 1).len())";
    assert!(typed_err(types, empty, unknown).contains("len"));
    // An array keeps its `len()`, and branches that differ in type are refused, whichever of them would be taken.
    let ok_query = "#values.filter_match(|Login { names, .. }| (if true then names else names endif).len())";
    assert_eq!(typed_ok(types, value, ok_query), "1;");
    let mixed = "#values.filter_match(|Login { names, nick, .. }| (if true then names else nick endif).len())";
    for mixed in [
        mixed,
        "#values.filter_match(|Login { names, nick, .. }| (match 1 with 1 => names, _ => nick endmatch).len())",
        "#values.filter_match(|Login { names, nick, .. }| [names, nick])",
        "#values.filter_match(|Login { names, nick, password }| password.unwrap_or(\"\") in [names, nick])",
    ] {
        let e = typed_err(types, value, mixed);
        assert!(
            e.starts_with("before any value") && e.contains("no common type"),
            "{}",
            e
        );
    }
}

#[test]
fn raw_strings_are_read_as_they_are_in_a_values_file() {
    assert_eq!(ok(r#"r"a\n;b";"#, "#values"), r#""a\\n;b";"#);
    assert_eq!(ok(r##"r#"say "hi""#;"##, "#values"), r#""say \"hi\"";"#);
    // A raw string in a query is no different from one in the values.
    assert_eq!(ok("1;", r##"#values.map(|n| r"\d" + r#"a"b"#)"##), r#""\\da\"b";"#);
    assert_eq!(ok(r#""a\\b";"#, r#"#values.filter(|s| s == r"a\b")"#), r#""a\\b";"#);
    // The `r` of a longer name does not start one.
    assert_eq!(ok("1;", r#"#values.map(|bar| bar)"#), "1;");
    assert!(err("1;", "#values.map(|n| r\"oops)").contains("Unterminated string"));
}

#[test]
fn and_or_and_not_are_the_words_of_the_boolean_operators() {
    let numbers = "1; 2; 3; 4;";
    assert_eq!(ok(numbers, "#values.filter(|n| n > 1 and n < 4)"), "2; 3;");
    assert_eq!(ok(numbers, "#values.filter(|n| n == 1 or n == 4)"), "1; 4;");
    // `and` binds tighter than `or`, as `&&` does than `||`.
    assert_eq!(ok(numbers, "#values.filter(|n| n == 1 or n > 2 and n < 4)"), "1; 3;");
    assert_eq!(ok(numbers, "#values.filter(|n| not(n == 2))"), "1; 3; 4;");
    assert_eq!(ok(numbers, "#values.filter(|n| not(n == 2) and not(n == 3))"), "1; 4;");
    // Each word means what its symbol means, including the short circuit that skips the right side.
    assert_eq!(ok("1; 0;", "#values.filter(|n| n == 0 or 10 / n > 5)"), "1; 0;");
    // `not` is a function, so it needs its parentheses, and a negation shows on the page which side it covers.
    let e = err(numbers, "#values.filter(|n| not n == 2)");
    assert!(e.contains("not is a function"), "{}", e);
    // `not` is not reserved, so a variable of that name works before the infix words, which cannot start an operand.
    assert_eq!(ok("true; false;", "#values.map(|not| not and true)"), "true; false;");
    assert_eq!(ok("true; false;", "#values.map(|not| not or false)"), "true; false;");
    assert_eq!(ok("true; false;", "#values.map(|not| not in [true])"), "true; false;");
    assert_eq!(ok("true; false;", "#values.map(|not| not && true)"), "true; false;");
    // `not(...)` is an ordinary operand, so what follows it compares with its result.
    assert_eq!(ok(numbers, "#values.filter(|n| not(n == 2) == true)"), "1; 3; 4;");
}

#[test]
fn typed_in_and_ranges_are_checked_from_the_types_before_any_value() {
    let types = "enum E = E { s: String, low: Float, high: Float, d: Date };";
    // The type of every value is given, so that the closure parameters have a type.
    let typed_err = |text: &str| match typed(types, "", text, Some("E")) {
        Ok(out) => panic!("{} gave {}", text, out),
        Err(e) => e,
    };
    let typed_ok = |text: &str| typed(types, "", text, Some("E")).unwrap_or_else(|e| panic!("{} failed: {}", text, e));
    // A date is not in a range of times, nor of numbers, whether it is asked by `in` or by `contains`.
    let e = typed_err(r#"#values.filter(|e| e.d in TimeOfDay@"10:00"..TimeOfDay@"11:00")"#);
    assert!(e.contains("in compares a Date with a TimeOfDay"), "{}", e);
    let e = typed_err(r#"#values.filter(|e| (TimeOfDay@"10:00"..TimeOfDay@"11:00").contains(e.d))"#);
    assert!(e.contains("contains compares a Date with a TimeOfDay"), "{}", e);
    let e = typed_err("#values.filter(|e| e.d in 1..5)");
    assert!(e.contains("in compares a Date with a number"), "{}", e);
    typed_ok(r#"#values.filter(|e| e.d in Date@"2026-01-01"..Date@"2026-12-31")"#);
    // A string is not an array, so it cannot be on the right of `in`.
    let e = typed_err("#values.filter(|e| 1 in e.s)");
    assert!(
        e.contains("in needs an array or a range on its right, and was given a String"),
        "{}",
        e
    );
    // Only a range of whole numbers is iterated, and the types show that a range of Floats or of Strings is not.
    let e = typed_err("#values.flat_map(|e| (e.low..e.high).iter())");
    assert!(e.contains("A Float range cannot be iterated"), "{}", e);
    let e = typed_err("#values.flat_map(|e| (e.s..e.s).iter())");
    assert!(
        e.contains("Only a range of whole numbers can be iterated, and this is String"),
        "{}",
        e
    );
    typed_ok("#values.flat_map(|e| (1..3).iter())");
}

#[test]
fn in_asks_whether_a_value_is_in_an_array_or_a_range() {
    let numbers = "1; 2; 3; 4;";
    assert_eq!(ok(numbers, "#values.filter(|n| n in [2, 4])"), "2; 4;");
    assert_eq!(ok(numbers, "#values.filter(|n| not(n in [2, 4]))"), "1; 3;");
    assert_eq!(ok(numbers, "#values.filter(|n| n in 2..4)"), "2; 3;");
    assert_eq!(ok(numbers, "#values.filter(|n| n in 2..=4)"), "2; 3; 4;");
    // The ends of a range are arithmetic, which binds more tightly than the range.
    assert_eq!(ok(numbers, "#values.filter(|n| n in 1 + 1..2 * 2)"), "2; 3;");
    // `in` is a comparison, so it combines with `and` and does not chain.
    assert_eq!(ok(numbers, "#values.filter(|n| n in 1..3 and n != 2)"), "1;");
    assert!(err(numbers, "#values.filter(|n| n in [1] in [true])").contains("cannot be chained"));
    // A range is for anything that `<` works on, and a `Float` range is no problem for `in`.
    assert_eq!(ok("0.5; 1.5; 2.5;", "#values.filter(|x| x in 1.0..2.0)"), "1.5;");
    assert_eq!(
        ok(r#""a"; "m"; "z";"#, r#"#values.filter(|s| s in "b".."y")"#),
        r#""m";"#
    );
    assert_eq!(
        ok(
            "Date@\"2026-01-01\"; Date@\"2026-06-01\";",
            "#values.filter(|d| d in Date@\"2026-03-01\"..Date@\"2026-12-31\")"
        ),
        "Date@\"2026-06-01\";"
    );
    // `contains` says the same, for arrays and ranges, and stays a substring test on strings.
    assert_eq!(ok(numbers, "#values.filter(|n| (2..4).contains(n))"), "2; 3;");
    assert_eq!(ok(numbers, "#values.filter(|n| [2, 4].contains(n))"), "2; 4;");
    assert_eq!(ok(r#""abc";"#, r#"#values.filter(|s| s.contains("b"))"#), r#""abc";"#);
    // A string is no set: `in` is not a substring test.
    let e = err(numbers, r#"#values.filter(|n| n in "abc")"#);
    assert!(
        e.contains("in needs an array or a range on its right, and was given a String"),
        "{}",
        e
    );
    assert!(e.starts_with("before any value"), "{}", e);
    // The same is found when the value only shows at run time.
    let e = err(r#""abc";"#, r#"#values.filter(|s| 1 in s)"#);
    assert!(
        e.contains("in needs an array or a range on its right, and was given a String"),
        "{}",
        e
    );
    // The sides of a range must compare with the value.
    assert!(err(numbers, r#"#values.filter(|n| "a" in 1..3)"#).contains("no common type"));
}

#[test]
fn a_range_of_whole_numbers_iterates_only_through_iter() {
    assert_eq!(ok("0;", "(0..4).iter().collect()"), "[0, 1, 2, 3];");
    assert_eq!(ok("0;", "(0..=4).iter().map(|n| n * n).collect()"), "[0, 1, 4, 9, 16];");
    // An Int that is not negative is written with a plus sign, so it is still an Int when it is collected and read.
    assert_eq!(ok("0;", "(-1..=1).iter().collect()"), "[-1, +0, +1];");
    assert_eq!(
        ok("0;", "(-1..=1).iter().collect().iter().map(|n| n + -1)"),
        "-2; -1; +0;"
    );
    assert_eq!(ok("0;", "(3..3).iter().count()"), "0;");
    assert_eq!(ok("0;", "(5..2).iter().count()"), "0;");
    assert_eq!(ok("3;", "#values.flat_map(|n| (0..n).iter())"), "0; 1; 2;");
    // The ends of a range that is iterated are those of a `Nat` or an `Int`, which are 64 bits, and a range with
    // the largest or the smallest of them is iterated. One that is wider is an error and not a crash.
    assert_eq!(ok("0;", "(0..=18446744073709551615).iter().take(1)"), "0;");
    assert_eq!(
        ok("0;", "(-9223372036854775808..0).iter().take(1)"),
        "-9223372036854775808;"
    );
    let e = err("0;", "(0..18446744073709551616).iter().take(1)");
    assert!(
        e.contains("must have ends that fit in 64 bits") && e.contains("18446744073709551616"),
        "{}",
        e
    );
    assert!(err("0;", "(0..170141183460469231731687303715884105728).iter().take(1)").contains("fit in 64 bits"));
    let e = err("0;", "(0.5..2.5).iter()");
    assert!(e.contains("A Float range cannot be iterated"), "{}", e);
    let e = err("0;", r#"("a".."c").iter()"#);
    assert!(e.contains("Only a range of whole numbers can be iterated"), "{}", e);
    // A range is not a value that can be kept, and the iterator of it is needed to map over it.
    for query in [
        "#values.filter(|n| n == 1..3)",
        "#values.map(|n| 1..3)",
        "#values.filter(|n| (1..3).map(|m| m))",
    ] {
        let e = err("1;", query);
        assert!(e.contains("range"), "{}: {}", query, e);
    }
    assert!(err("1;", "#values.filter(|n| (1..3).first())").contains("A range has no method first"));
}

#[test]
fn strings() {
    // The length of a string is a count of characters or of bytes, and `len()` is refused, since it could mean either.
    assert_eq!(ok(r#""héllo";"#, "#values.map(|s| s.char_count())"), "5;");
    assert_eq!(ok(r#""héllo";"#, "#values.map(|s| s.byte_len())"), "6;");
    let named = "Strings have no len(); use char_count() for characters or byte_len() for bytes";
    // Where nothing fixes the receiver as a string it is refused as the value arrives, and where the text of the query
    // does, it is refused before any value.
    let e = err(r#""héllo";"#, "#values.map(|s| s.len())");
    assert!(e.contains(named), "{}", e);
    let e = err(r#""héllo";"#, r#"#values.map(|s| "abc".len())"#);
    assert!(e.starts_with("before any value") && e.contains(named), "{}", e);
    assert_eq!(ok(r#""héllo";"#, "#values.map(|s| s.char_strings().count())"), "5;");
    assert!(err(r#""a";"#, "#values.map(|s| s.chars().count())").contains("char_strings"));
    assert_eq!(ok(r#""a,b";"#, "#values.flat_map(|s| s.split(\",\"))"), r#""a"; "b";"#);
    assert_eq!(ok(r#""ab";"#, r#"#values.map(|s| s + "c")"#), r#""abc";"#);
}

#[test]
fn equality_and_booleans() {
    assert_eq!(ok("1.50; 2.0;", "#values.filter(|x| x == 1.5).count()"), "1;");
    assert_eq!(ok("{ a: 1, b: 2 };", "#values.map(|r| r == { b: 2, a: 1 })"), "true;");
    assert_eq!(ok("true; True; false;", "#values.filter(|b| b).count()"), "2;");
    assert!(err("1;", "#values.filter(|n| n)").contains("Expected a Bool"));
}

#[test]
fn values_once_and_outside_closures() {
    assert!(err("1;", "#values.map(|v| #values.count())").contains("inside a closure"));
}

#[test]
fn a_const_reference_needs_the_types() {
    let e = err("origin;", "#values.map(|p| p.x)");
    assert!(
        e.contains("origin is a const") && e.contains("supply the types"),
        "{}",
        e
    );
}

// Typed queries.

/// Runs a typed query over the values in `input`, with the declarations in `types`, as `query` does.
fn typed(types: &str, input: &str, text: &str, type_text: Option<&str>) -> Result<String, String> {
    typed_with(types, input, text, type_text, &crate::CheckOptions::default())
}

/// Runs a typed query as `typed` does, with the given options for the check.
fn typed_with(
    types: &str,
    input: &str,
    text: &str,
    type_text: Option<&str>,
    options: &crate::CheckOptions,
) -> Result<String, String> {
    let expr = prepare(text, true).map_err(|d| format!("before any value: {}", d))?;
    let sources = vec![
        crate::prelude_source(),
        Source {
            name: "in.types".to_string(),
            text: types.to_string(),
        },
        Source {
            name: "in.values".to_string(),
            text: input.to_string(),
        },
    ];
    let layout = crate::plain_layout(&sources);
    let names = constructor_names(&expr);
    let mut written = String::new();
    let result = crate::query_typed(&sources, &layout, options, &names, type_text, &mut |inputs| {
        run_typed(&expr, inputs, &mut |v| {
            written.push_str(&render(v, true));
            Ok(())
        })
    });
    let shown = written.trim_end().replace(";\n", "; ");
    match result {
        Ok(()) => Ok(shown),
        Err(crate::QueryTypedError::Invalid(ds)) => Err(format!("invalid: {}", ds[0])),
        Err(crate::QueryTypedError::Query(d)) | Err(crate::QueryTypedError::Run(RunError::Query(d))) => {
            Err(format!("before any value: {}", d))
        }
        Err(crate::QueryTypedError::Run(RunError::Failed(Failure::Error(d)))) => Err(format!("{}after: {}", d, shown)),
        Err(crate::QueryTypedError::Run(e)) => Err(format!("{:?}", e)),
    }
}

fn typed_ok(types: &str, input: &str, text: &str) -> String {
    typed(types, input, text, None).unwrap_or_else(|e| panic!("{} failed: {}", text, e))
}

fn typed_err(types: &str, input: &str, text: &str) -> String {
    match typed(types, input, text, None) {
        Ok(out) => panic!("{} gave {}", text, out),
        Err(e) => e,
    }
}

#[test]
fn e11b_a_named_argument_typed() {
    let types = "enum R = Record(Bool, right: Bool);";
    assert_eq!(
        typed_ok(types, RECORDS, "#values.flat_map(|rs| rs.iter().map(|r| r.right))"),
        "false; false;"
    );
    assert_eq!(
        typed_ok(
            types,
            "Record(true, right: false);",
            "#values.filter_match(|Record(_, right: r)| r)"
        ),
        "false;"
    );
}

#[test]
fn e20_typed_a_nat_in_a_float_field_is_a_float() {
    let types = "enum M = M { y: Float };";
    assert_eq!(
        typed_ok(
            types,
            "M { y: 1.5 }; M { y: 5 };",
            "#values.filter(|m| m.y > 0.0).count()"
        ),
        "2;"
    );
    // The value keeps its text, and the cast to its own kind does nothing.
    assert_eq!(typed_ok(types, "M { y: 5 };", "#values.map(|m| m.y as Float)"), "5;");
    assert_eq!(typed_ok(types, "M { y: 5 };", "#values.map(|m| m.y * 2.0)"), "10.0;");
}

const SHAPES: &str = "enum Shape = Circle { r: Float }, Dot;\nenum T = T(a: Nat, b?: Shape);\nconst origin = T(a: 3);";

#[test]
fn typed_defaults_consts_and_positions() {
    let input = "T(a: 1); origin; T(2, Circle { r: 1.0 });";
    assert_eq!(
        typed_ok(SHAPES, input, "#values.map(|t| t.b)"),
        "Circle { r: 0.0 }; Circle { r: 0.0 }; Circle { r: 1.0 };"
    );
    assert_eq!(typed_ok(SHAPES, input, "#values.map(|t| t.0)"), "1; 3; 2;");
    assert_eq!(
        typed_ok(SHAPES, input, "#values.map(|t| t.update(|t| t.a = 7))"),
        "T(a: 7); T(a: 7); T(7, Circle { r: 1.0 });"
    );
}

#[test]
fn typed_an_omitted_time_of_day_is_midnight() {
    let types = "enum Alarm = Alarm(label: String, at?: TimeOfDay);";
    assert_eq!(
        typed_ok(types, "Alarm(\"wake\");", "#values.map(|a| a.at)"),
        "TimeOfDay@\"00:00:00\";"
    );
}

#[test]
fn typed_names_are_resolved() {
    let input = "T(a: 1, b: Dot); T(a: 2, b: Circle { r: 1.0 });";
    assert_eq!(typed_ok(SHAPES, input, "#values.filter(|t| t.b == Dot).count()"), "1;");
    let e = typed_err(SHAPES, input, "#values.map(|t| Squar)");
    assert!(
        e.starts_with("before any value") && e.contains("Unknown constructor Squar"),
        "{}",
        e
    );
}

#[test]
fn typed_values_are_checked_before_the_query_runs() {
    let e = typed_err(SHAPES, "T(a: 1); T(a: \"x\");", "#values");
    assert!(e.starts_with("invalid") && e.contains("in.values"), "{}", e);
}

#[test]
fn typed_update_must_fit() {
    let e = typed_err(SHAPES, "T(a: 1);", r#"#values.map(|t| t.update(|t| t.a = "x"))"#);
    assert!(e.contains("does not fit") && e.contains("of type Nat"), "{}", e);
}

#[test]
fn typed_with_a_type_for_every_value() {
    let e = typed(SHAPES, "T(a: 1);", "#values", Some("Shape")).unwrap_err();
    assert!(e.starts_with("invalid") && e.contains("Expected Shape"), "{}", e);
    assert_eq!(typed(SHAPES, "Dot;", "#values", Some("Shape")).unwrap(), "Dot;");
}

const CONFIG: &str = "enum Config = Config { name: String, port: Nat };";

#[test]
fn e37_typed_a_value_of_the_wrong_type_is_found_up_front() {
    let e = typed(
        CONFIG,
        r#"Config { name: "h", port: 80 };"#,
        r#"#values.map(|c| c.update(|c| c.port = "x"))"#,
        Some("Config"),
    )
    .unwrap_err();
    assert!(
        e.starts_with("before any value") && e.contains("does not fit") && e.contains("Nat"),
        "{}",
        e
    );
    assert_eq!(
        typed(
            CONFIG,
            r#"Config { name: "h", port: 80 };"#,
            "#values.map(|c| c.update(|c| c.port = 8080))",
            Some("Config")
        )
        .unwrap(),
        r#"Config { name: "h", port: 8080 };"#
    );
}

#[test]
fn typed_fields_are_checked_up_front() {
    let e = typed(CONFIG, "", "#values.map(|c| c.prot)", Some("Config")).unwrap_err();
    assert!(
        e.starts_with("before any value") && e.contains("No constructor of Config has a field or a parameter prot"),
        "{}",
        e
    );
    let e = typed(SHAPES, "", "#values.filter_match(|Circle { radius }| radius)", None).unwrap_err();
    assert!(
        e.starts_with("before any value") && e.contains("Circle has no field radius"),
        "{}",
        e
    );
}

#[test]
fn dates_and_times_are_compared_by_what_they_say() {
    let input = r#"Date@"2026-12-05"; Date@"2025-01-01";"#;
    assert_eq!(
        ok(input, r#"#values.filter(|d| d > Date@"2026-01-01")"#),
        r#"Date@"2026-12-05";"#
    );
    assert_eq!(
        ok(
            r#"OffsetDateTime@"2026-12-05T14:30+01:00";"#,
            r#"#values.map(|t| t == OffsetDateTime@"2026-12-05T13:30Z")"#
        ),
        "true;"
    );
    assert_eq!(
        ok(
            r#"TimeOfDay@"10:00";"#,
            r#"#values.map(|t| match t with TimeOfDay@"10:00:00" => 1, _ => 2 endmatch)"#
        ),
        "1;"
    );
    let e = err(input, r#"#values.map(|d| d == TimeOfDay@"10:00")"#);
    assert!(e.contains("A Date is compared with a TimeOfDay"), "{}", e);
    let e = err(input, r#"#values.map(|d| d < "x")"#);
    assert!(e.contains("compares numbers, strings, dates or times"), "{}", e);
    let e = err(input, r#"#values.map(|d| Colour@"x")"#);
    assert!(e.contains("Unknown literal type Colour"), "{}", e);
}

#[test]
fn dates_and_times_have_their_parts() {
    let input = r#"OffsetDateTime@"2026-12-05T14:30:15.5-01:30";"#;
    assert_eq!(
        ok(
            input,
            "#values.map(|t| [t.year(), t.month(), t.day(), t.hour(), t.minute(), t.second(), t.nanosecond()])"
        ),
        "[2026, 12, 5, 14, 30, 15, 500000000];"
    );
    assert_eq!(ok(input, "#values.map(|t| t.offset_minutes())"), "-90;");
    assert_eq!(ok(input, "#values.map(|t| t.date())"), r#"Date@"2026-12-05";"#);
    assert_eq!(ok(input, "#values.map(|t| t.time())"), r#"TimeOfDay@"14:30:15.5";"#);
}

#[test]
fn dates_and_times_have_arithmetic_and_differences() {
    let date = r#"Date@"2026-01-31";"#;
    assert_eq!(ok(date, "#values.map(|d| d.add_months(1))"), r#"Date@"2026-02-28";"#);
    assert_eq!(ok(date, "#values.map(|d| d.add_weeks(-1))"), r#"Date@"2026-01-24";"#);
    // The amount may be a Nat however it is obtained, as well as an Int.
    assert_eq!(
        ok(date, r#"#values.map(|d| d.add_days("xy".char_count()))"#),
        r#"Date@"2026-02-02";"#
    );
    assert_eq!(
        ok(date, r#"#values.map(|d| d.add_days("xy".char_count() as Int))"#),
        r#"Date@"2026-02-02";"#
    );
    assert_eq!(
        ok(
            r#"E { on: Date@"2026-01-31", n: 2 };"#,
            "#values.map(|e| e.on.add_days(e.n))"
        ),
        r#"Date@"2026-02-02";"#
    );
    assert_eq!(ok(date, r#"#values.map(|d| d.days_since(Date@"2026-02-01"))"#), "-1;");
    assert_eq!(
        ok(r#"TimeOfDay@"23:00";"#, "#values.map(|t| t.add_hours(2))"),
        r#"TimeOfDay@"01:00:00";"#
    );
    let moment = r#"DateTime@"2026-01-01T00:00:00";"#;
    for (other, expected) in [("2026-01-01T00:00:01.5", "-1;"), ("2025-12-31T23:59:58.5", "+1;")] {
        let query = format!(r#"#values.map(|t| t.seconds_since(DateTime@"{other}"))"#);
        assert_eq!(ok(moment, &query), expected);
    }
    for (input, text, message) in [
        (
            date,
            "#values.map(|d| d.add_years(8000))",
            "outside the years 0000 to 9999",
        ),
        (date, "#values.map(|d| d.hour())", "A Date has no method hour"),
        (
            date,
            "#values.map(|d| d.add_days(1.5))",
            "add_days needs an Int or a Nat, and this is a Float",
        ),
        (
            date,
            r#"#values.map(|d| d.add_days("x"))"#,
            "add_days needs an Int or a Nat, and this is a String",
        ),
        (
            r#"E { on: Date@"2026-01-31", n: "x" };"#,
            "#values.map(|e| e.on.add_days(e.n))",
            "add_days takes an Int or a Nat, and this is a String",
        ),
        (
            date,
            r#"#values.map(|d| d.days_since(TimeOfDay@"10:00"))"#,
            "days_since takes a Date",
        ),
        (r#""x";"#, "#values.map(|s| s.year())", "A String has no method year"),
        (date, "#values.map(|d| d.add_days())", "add_days takes 1 argument(s)"),
    ] {
        let e = err(input, text);
        assert!(e.contains(message), "{}: {}", text, e);
    }
}

#[test]
fn typed_methods_are_refused_before_the_query_runs() {
    let types = "enum E = E { on: Date, n: Nat, s: String };";
    for text in [
        "#values.map(|e| e.on.hour())",
        "#values.map(|e| e.on.add_days(e.s))",
        r#"#values.map(|e| e.on.days_since(TimeOfDay@"10:00"))"#,
        "#values.map(|e| e.on.add_days(1).seconds_since(e.on))",
    ] {
        let e = typed(types, "", text, Some("E")).unwrap_err();
        assert!(e.starts_with("before any value"), "{}: {}", text, e);
    }
    let input = r#"E { on: Date@"2026-12-05", n: 3, s: "x" };"#;
    assert_eq!(
        typed_ok(types, input, "#values.map(|e| e.on.add_days(e.n))").trim_end(),
        r#"Date@"2026-12-08";"#
    );
}

#[test]
fn typed_dates_are_refused_before_the_query_runs() {
    let types = "enum E = E { on: Date };";
    for text in [
        r#"#values.map(|e| e.on == TimeOfDay@"10:00")"#,
        r#"#values.map(|e| e.on < "x")"#,
        "#values.map(|e| e.on == 1)",
        "#values.map(|e| 1.5 < e.on)",
        "#values.map(|e| e.on != -1)",
        "#values.map(|e| e.on == (1 as Int))",
        "#values.map(|e| e.on >= 1 + 1)",
        r#"#values.map(|e| match e.on with TimeOfDay@"10:00" => 1, _ => 2 endmatch)"#,
    ] {
        let e = typed(types, "", text, Some("E")).unwrap_err();
        assert!(e.starts_with("before any value"), "{}: {}", text, e);
    }
}

#[test]
fn typed_patterns_must_be_of_the_type() {
    let e = typed(SHAPES, "", "#values.filter_match(|Circle { .. }| 1)", Some("T")).unwrap_err();
    assert!(e.contains("never matches a value of T"), "{}", e);
}

#[test]
fn typed_match_must_be_exhaustive() {
    let e = typed(
        SHAPES,
        "",
        "#values.map(|s| match s with Circle { r } => r, endmatch)",
        Some("Shape"),
    )
    .unwrap_err();
    assert!(
        e.starts_with("before any value") && e.contains("does not cover Dot of Shape"),
        "{}",
        e
    );
    assert_eq!(
        typed(
            SHAPES,
            "Dot; Circle { r: 2.0 };",
            "#values.map(|s| match s with Circle { r } => r, Dot => 0.0, endmatch)",
            Some("Shape")
        )
        .unwrap(),
        "0.0; 2.0;"
    );
    // Without a type for the values, the match is checked at each value.
    let e = typed_err(
        SHAPES,
        "Dot;",
        "#values.map(|s| match s with Circle { r } => r, endmatch)",
    );
    assert!(e.contains("No arm"), "{}", e);
}

// The review of the pull request.

#[test]
fn a_branch_takes_the_common_kind_of_the_branches() {
    assert_eq!(
        ok("1;", "#values.map(|v| (if true then 1 else (2.0 as Float) endif) / 2)"),
        "0.5;"
    );
    assert_eq!(
        ok("1;", "#values.map(|v| (match v { 1 => 1, _ => 2.0 as Float }) / 2)"),
        "0.5;"
    );
}

#[test]
fn an_array_literal_takes_the_common_kind_of_its_elements() {
    assert_eq!(
        ok("0;", "#values.map(|v| [1, 2.0 as Float].iter().collect())"),
        "[1.0, 2.0];"
    );
    let e = err("0;", "#values.map(|v| [1.5, 1, 0 as Nat])");
    assert!(
        e.starts_with("before any value") && e.contains("no common type"),
        "{}",
        e
    );
}

#[test]
fn methods_need_a_receiver_that_has_them() {
    let e = err("0;", "#values.map(|v| 1.trim())");
    assert!(
        e.starts_with("before any value") && e.contains("A Nat has no method trim"),
        "{}",
        e
    );
    let e = err("0;", r#"#values.map(|v| "a".first())"#);
    assert!(
        e.starts_with("before any value") && e.contains("has no method first"),
        "{}",
        e
    );
}

#[test]
fn a_predicate_cannot_give_an_iterator() {
    let e = err("0;", "#values.filter(|v| [1].iter()).count()");
    assert!(
        e.starts_with("before any value") && e.contains("must give a Bool"),
        "{}",
        e
    );
    let e = err("0;", "#values.filter_map(|v| [1].iter())");
    assert!(
        e.starts_with("before any value") && e.contains("must give an Option"),
        "{}",
        e
    );
}

#[test]
fn true_in_a_branch_fixes_a_bool() {
    let e = err(
        r#"{ ok: true, x: "s" };"#,
        "#values.map(|v| if v.ok then v.x else true endif)",
    );
    assert!(e.contains("no common type"), "{}", e);
}

#[test]
fn nesting_through_conditions_and_bindings_is_limited() {
    // The parser is allowed the stack of a main thread, which a test thread is smaller than in a debug build.
    crate::test_support::on_a_main_sized_stack(|| {
        let mut deep = "true".to_string();
        for _ in 0..300 {
            deep = format!("if {} then true else false endif", deep);
        }
        let e = err("0;", &format!("#values.map(|v| {})", deep));
        assert!(e.contains("nested more than"), "{}", e);
        let e = err(
            "0;",
            &format!("#values.map(|v| match v with {}_ => 1 endmatch)", "a @ ".repeat(300)),
        );
        assert!(e.contains("nested more than"), "{}", e);
    });
}

#[test]
fn typed_collect_and_options_keep_the_kind_of_a_number() {
    let types = "enum Unused = Unused;";
    assert_eq!(
        typed(types, "5; 2.0;", "#values.collect()", Some("Float")).unwrap(),
        "[5, 2.0];"
    );
    assert_eq!(
        typed(
            types,
            "5; 2.0;",
            "#values.collect().iter().map(|n| n / 2)",
            Some("Float")
        )
        .unwrap(),
        "2.5; 1.0;"
    );
    assert_eq!(
        typed(types, "5;", "#values.next().unwrap_or(0.0) / 2", Some("Float")).unwrap(),
        "2.5;"
    );
}

#[test]
fn typed_a_scalar_const_is_seen_into_for_arithmetic() {
    assert_eq!(typed_ok("const five = 5;", "five;", "#values.map(|n| n + 1)"), "6;");
    assert_eq!(typed_ok("const five = 5;", "five;", "#values.map(|n| n as Int)"), "+5;");
}

#[test]
fn typed_equality_uses_the_types_of_the_parts() {
    let types = "enum M = M { a: [Float], b: [Float] };";
    assert_eq!(
        typed_ok(types, "M { a: [5], b: [5.0] };", "#values.map(|m| m.a == m.b)"),
        "true;"
    );
}

#[test]
fn typed_equality_sees_the_parameters_and_not_how_the_arguments_are_written() {
    let types = "enum P = P(x?: Nat, y?: Nat);";
    let input = "P(); P(0); P(x: 0); P(y: 0); P(y: 0, x: 0); P(0, y: 0); P(y: 1); P(1);";
    assert_eq!(typed_ok(types, input, "#values.filter(|p| p == P(0)).count()"), "6;");
    assert_eq!(typed_ok(types, input, "#values.filter(|p| P(0, 0) != p).count()"), "2;");
    assert_eq!(
        typed_ok(types, input, "#values.filter(|p| p in [P(0, 1), P(x: 1)]).count()"),
        "2;"
    );
}

#[test]
fn typed_fields_of_different_types_are_not_taken_to_be_the_first() {
    let types = "enum W<T> = W(T);\nenum Choice = A { x: W<{ a: Nat }> }, B { x: W<{ b: Nat }> };";
    assert_eq!(
        typed(
            types,
            "B { x: W({ b: 1 }) };",
            "#values.map(|v| v.x.0.b)",
            Some("Choice")
        )
        .unwrap(),
        "1;"
    );
}

#[test]
fn typed_alternatives_that_disagree_leave_a_binding_unknown() {
    let types = "enum Choice = A({ a: Nat }), B({ b: Nat });";
    assert_eq!(
        typed(
            types,
            "B({ b: 1 });",
            "#values.filter_match(|(A(x) | B(x))| x.b)",
            Some("Choice")
        )
        .unwrap(),
        "1;"
    );
}

#[test]
fn typed_update_checks_the_parts_of_the_new_value() {
    let types = "enum P = P { a: Nat };\nenum C = C { xs: [Nat], p: P };";
    let input = "C { xs: [1], p: P { a: 1 } };";
    // At the value, without --type.
    let e = typed_err(types, input, r#"#values.map(|c| c.update(|c| c.xs = ["bad"]))"#);
    assert!(e.contains("does not fit") && e.contains("of type [Nat]"), "{}", e);
    // A constructor shows what is wrong with it whatever the value, so it is refused before any arrives.
    let e = typed_err(types, input, r#"#values.map(|c| c.update(|c| c.p = P { a: "x" }))"#);
    assert!(
        e.starts_with("before any value") && e.contains("The field a of P is given a String"),
        "{}",
        e
    );
    assert_eq!(
        typed_ok(
            types,
            input,
            "#values.map(|c| c.update(|c| c.xs = [2, 3]).update(|c| c.p = P { a: 4 }))"
        ),
        "C { xs: [2, 3], p: P { a: 4 } };"
    );
    // Before the query runs, with --type.
    let e = typed(
        types,
        input,
        r#"#values.map(|c| c.update(|c| c.xs = ["bad"]))"#,
        Some("C"),
    )
    .unwrap_err();
    assert!(
        e.starts_with("before any value") && e.contains("of type [Nat]"),
        "{}",
        e
    );
    let e = typed(
        types,
        input,
        r#"#values.map(|c| c.update(|c| c.p = P { b: 1 }))"#,
        Some("C"),
    )
    .unwrap_err();
    assert!(e.starts_with("before any value"), "{}", e);
}

const BUILT: &str = "enum Box = Box { w: Float, h: Float }, Rect(w?: Float, h?: Float), Pt(Nat, Nat), Dot, Ns[Nat];\n\
                     enum Held<T> = Held { of: T, n: Nat };\n\
                     enum In = In { s: String, n: Nat, o: Option<Nat>, f: Float };\n\
                     const half: Float = 5;";

#[test]
fn typed_a_constructor_must_be_built_as_it_is_declared() {
    for (built, expected) in [
        ("Box { w: 3.0 }", "Missing field h in Box"),
        ("Box {}", "Missing field w in Box"),
        ("Box { w: 3.0, h: 1.0, z: 1 }", "Box has no field z"),
        ("Box(1.0, 2.0)", "Constructor Box takes a record"),
        ("Box", "Constructor Box takes a record"),
        ("Rect { w: 1.0, h: 1.0 }", "Constructor Rect takes a tuple"),
        ("Rect", "Constructor Rect takes a tuple"),
        ("Ns(1)", "Constructor Ns takes an array"),
        ("Dot()", "Constructor Dot takes no fields"),
        ("Pt(3)", "Constructor Pt takes 2 value(s) but has 1"),
        ("Pt(3, 4, 5)", "Constructor Pt takes 2 value(s) but has 3"),
        ("Rect(1.0, w: 3.0)", "Argument w is given more than once in Rect"),
        ("Rect(z: 3.0)", "Rect has no parameter z"),
        (
            "Box { w: 3.0, h: \"x\" }",
            "The field h of Box is given a String, which does not fit its type, Float",
        ),
        (
            "Rect(h: \"x\")",
            "The argument h of Rect is given a String, which does not fit its type, Float",
        ),
        (
            "Pt(1, \"x\")",
            "Argument 2 of Pt is given a String, which does not fit its type, Nat",
        ),
        ("Pt(1, -2)", "does not fit its type, Nat"),
        ("Pt(1, [2.5][0])", "does not fit its type, Nat"),
        ("Pt(1, 1 + 2.5)", "does not fit its type, Nat"),
        ("Ns[1, 2.5]", "An element of Ns is given a Float"),
        ("Held { of: 1, n: \"x\" }", "The field n of Held is given a String"),
        ("Some(Pt(3))", "Constructor Pt takes 2 value(s) but has 1"),
        (
            "In { s: \"a\", n: 1, o: 1, f: 1.0 }",
            "The field o of In is given a Nat",
        ),
        (
            "In { s: \"a\", n: 1, o: Some(\"a\"), f: 1.0 }",
            "does not fit its type, Option<Nat>",
        ),
        ("In { n: \"a\", ..v }", "The field n of In is given a String"),
        ("In { z: 1, ..v }", "In has no field z"),
    ] {
        let e = typed_err(BUILT, "", &format!("#values.map(|v| {})", built));
        assert!(
            e.starts_with("before any value") && e.contains(expected),
            "{}: {}",
            built,
            e
        );
    }
}

#[test]
fn typed_a_base_of_another_type_is_refused_before_the_query_runs() {
    let input = "In { s: \"a\", n: 1, o: Some(2), f: 5 };";
    for (built, given) in [
        ("Box { ..v.n }", "a Nat"),
        ("Box { w: 1.0, ..v }", "a value of In"),
        ("In { n: 1, ..v.o }", "a value of Option"),
        ("if false then In { ..v.s } else v endif", "a String"),
    ] {
        let e = typed(BUILT, input, &format!("#values.map(|v| {})", built), Some("In")).unwrap_err();
        assert!(
            e.starts_with("before any value") && e.contains("with a record, but this is ") && e.contains(given),
            "{}: {}",
            built,
            e
        );
    }
    // The type of the base does not tell which constructor of the enum it is.
    let e = typed_err(BUILT, input, "#values.map(|v| Box { ..Dot })");
    assert!(
        e.contains("The base of Box { .. } must be a Box with a record, but this is the constructor Dot")
            && e.contains("after: "),
        "{}",
        e
    );
    // A field that is given may change the type arguments of the base.
    typed_ok(
        BUILT,
        input,
        "#values.map(|v| Held { of: \"a\", ..Held { of: 1, n: 2 } })",
    );
}

#[test]
fn typed_the_fields_that_come_from_a_base_must_fit_the_expected_type() {
    let types = "enum G<T> = G { x: T, n: Nat };\n\
                 enum O = O(G<Nat>), R({ a: Nat, b: Nat }), F(G<Float>);\n\
                 enum In = In { s: G<String>, k: G<Nat>, r: { a: Nat, b: String } };";
    let input = "In { s: G { x: \"a\", n: 1 }, k: G { x: 1, n: 1 }, r: { a: 1, b: \"b\" } };";
    let run = |built: &str| {
        // The branch is never taken, so only the check before the query runs can refuse it.
        let query = format!("#values.map(|v| if false then {} else O(v.k) endif)", built);
        typed(types, input, &query, Some("In"))
    };
    for built in [
        "O(G { ..v.s })",
        "O(G { n: 2, ..v.s })",
        "O(G { ..G { x: \"bad\", n: 1 } })",
        "O(G { ..G { n: 1, ..v.s } })",
        "O(G { ..G { n: 1, ..G { x: \"bad\", n: 2 } } })",
        "R({ ..v.r })",
        "R({ ..{ a: 1, b: \"bad\" } })",
        "R({ b: 1, ..{ a: 1, c: 1 } })",
    ] {
        let e = run(built).expect_err(built);
        assert!(
            e.starts_with("before any value") && e.contains("does not fit its type"),
            "{}: {}",
            built,
            e
        );
    }
    for built in [
        "O(G { ..v.k })",
        "O(G { x: 1, ..v.s })",
        "O(G { x: 1, ..G { x: \"a\", n: 1 } })",
        "O(G { ..G { x: 1, ..v.s } })",
        "F(G { ..v.k })",
        "R({ b: 1, ..v.r })",
        "R({ b: 1, ..{ a: 1, b: \"b\" } })",
    ] {
        run(built).unwrap_or_else(|e| panic!("{}: {}", built, e));
        typed(types, input, &format!("#values.map(|v| {})", built), Some("In"))
            .unwrap_or_else(|e| panic!("{}: {}", built, e));
    }
}

#[test]
fn typed_a_const_from_the_data_fits_where_its_type_does() {
    let types = "enum In = In { d: Date, t: TimeOfDay, r: Regex };\n\
                 enum Out = Out(Date), Rec { d: Date }, Arr[Date], Time(TimeOfDay), Re(Regex), Num(Nat),\n\
                 Deep { r: { d: Date }, a: [Date], o: Option<Date> };\n\
                 const day: Date = Date@\"2026-12-29\";\n\
                 const noon: TimeOfDay = TimeOfDay@\"12:00:00\";\n\
                 const re: Regex = Regex@\"a+\";";
    let input = "In { d: day, t: noon, r: re };";
    for built in [
        "Out(v.d)",
        "Rec { d: v.d }",
        "Arr[v.d]",
        "Time(v.t)",
        "Re(v.r)",
        "Deep { r: { d: v.d }, a: [v.d], o: Some(v.d) }",
        "v.update(|v| v.d = v.d)",
    ] {
        for ty in [None, Some("In")] {
            typed(types, input, &format!("#values.map(|v| {})", built), ty)
                .unwrap_or_else(|e| panic!("{}: {}", built, e));
        }
    }
    for built in ["Out(v.t)", "Rec { d: v.t }", "Num(v.d)", "Time(v.d)"] {
        for ty in [None, Some("In")] {
            let e = typed(types, input, &format!("#values.map(|v| {})", built), ty).unwrap_err();
            assert!(e.contains("does not fit its type"), "{}: {}", built, e);
        }
    }
}

#[test]
fn typed_a_constructor_that_fits_its_declaration_is_built() {
    let input = "In { s: \"a\", n: 1, o: Some(2), f: 5 };";
    for built in [
        "Box { w: 3, h: +1 }",
        "Rect(1.0)",
        "Rect(h: 1.0)",
        "Pt(1, 1 + 2)",
        "Dot",
        "Ns[]",
        "Ns[1, 2]",
        "Held { of: \"a\", n: 1 }",
        "Held { of: [1, 2.5], n: 1 }",
        "In { n: 7, ..v }",
        "In { s: \"b\", n: 1, o: None, f: 2 }",
        "In { s: \"b\", n: 1, o: null, f: half }",
        "Box { w: v.f, h: v.n }",
        "Pt(v.n, v.o.unwrap_or(0))",
        "Pt(v.n, if v.n > 0 then 1 else 2 endif)",
    ] {
        typed_ok(BUILT, input, &format!("#values.map(|v| {})", built));
        typed(BUILT, input, &format!("#values.map(|v| {})", built), Some("In"))
            .unwrap_or_else(|e| panic!("{}: {}", built, e));
    }
}

#[test]
fn typed_a_part_of_a_constructor_whose_type_is_not_known_is_checked_when_it_is_built() {
    let input = "In { s: \"a\", n: 1, o: Some(2), f: 5 };";
    for (built, expected) in [
        (
            "Pt(1, v.s)",
            "Argument 2 of Pt is given a String, which does not fit its type, Nat",
        ),
        (
            "Pt(1, v.f)",
            "Argument 2 of Pt is given a Float, which does not fit its type, Nat",
        ),
        ("Rect(h: v.s)", "The argument h of Rect is given a String"),
        ("Box { w: 1.0, h: v.s }", "The field h of Box is given a String"),
        ("Ns[v.s]", "An element of Ns is given a String"),
        ("In { n: v.s, ..v }", "The field n of In is given a String"),
    ] {
        let query = format!("#values.map(|v| {})", built);
        // Without --type nothing is known of a value until it arrives.
        let e = typed_err(BUILT, input, &query);
        assert!(
            !e.starts_with("before any value") && e.contains(expected),
            "{}: {}",
            built,
            e
        );
        let e = typed(BUILT, input, &query, Some("In")).unwrap_err();
        assert!(
            e.starts_with("before any value") && e.contains(expected),
            "{}: {}",
            built,
            e
        );
    }
}

const GENERIC: &str = "enum Pair<T> = Pair(T, other: T);\n\
                       enum List<T> = Nil, Cons { head: T, tail: List<T> };\n\
                       enum Box<T> = Box { of: T };\n\
                       enum Two<A, B> = Two(A, B), Same[A];\n\
                       enum Tri<T> = Tri(T, T, T);\n\
                       enum Tree<T> = Leaf, Node(T, [Tree<T>]);\n\
                       enum V = V { s: String, n: Nat, f: Float, ns: List<Nat>, p: Pair<Nat>, o: Option<Nat> };\n\
                       const five: Nat = 5;";
const GENERIC_INPUT: &str = "V { s: \"x\", n: 1, f: 2, ns: Cons { head: 1, tail: Nil }, p: Pair(1, 2), o: None };";

#[test]
fn typed_the_parts_of_a_generic_constructor_must_agree() {
    let of_pair = |given: &str, wanted: &str| {
        format!("The argument other of Pair is given {given}, which does not fit its type, {wanted} (")
    };
    let of_tail = |given: &str, wanted: &str| {
        format!("The field tail of Cons is given a value of {given}, which does not fit its type, {wanted} (")
    };
    for (built, expected) in [
        ("Pair(1, \"a\")", of_pair("a String", "Nat")),
        ("Pair(five, \"a\")", of_pair("a String", "Nat")),
        (
            "Pair(Some(1), Some(\"a\"))",
            of_pair("a value of Option<String>", "Option<Nat>"),
        ),
        ("Pair([1], [\"a\"])", of_pair("a value of [String]", "[Nat]")),
        (
            "Pair({ a: 1 }, { a: \"a\" })",
            of_pair("a value of { a: String }", "{ a: Nat }"),
        ),
        (
            "Pair(Two(None, 1), Two(1, None))",
            of_pair("a value of Two<Nat, Option<_>>", "Two<Option<_>, Nat>"),
        ),
        (
            "Cons { head: 1, tail: Cons { head: \"a\", tail: Nil } }",
            of_tail("List<String>", "List<Nat>"),
        ),
        (
            "Cons { head: \"a\", ..Cons { head: 1, tail: Cons { head: 1, tail: Nil } } }",
            of_tail("List<Nat>", "List<String>"),
        ),
        (
            "Node(1, [Node(\"a\", [])])",
            "Argument 2 of Node is given a value of [Tree<String>]".into(),
        ),
        (
            "Same[Some(1), Some(\"a\")]",
            "An element of Same is given a value of Option<String>".into(),
        ),
        ("Pair(1, Pair(1, 1))", of_pair("a value of Pair<Nat>", "Nat")),
        // The base is a List<Nat>, so what comes from it is that of one, even if it is Nil.
        (
            "Cons { head: \"a\", ..Cons { head: 1, tail: Nil } }",
            of_tail("List<Nat>", "List<String>"),
        ),
        // What is wrong shows, although nothing is known of the first part before a value arrives.
        (
            "Tri(v.n, 1, \"a\")",
            "Argument 3 of Tri is given a String, which does not fit its type, Nat".into(),
        ),
    ] {
        let e = typed_err(GENERIC, "", &format!("#values.map(|v| {})", built));
        assert!(
            e.starts_with("before any value") && e.contains(&expected),
            "{}: {}",
            built,
            e
        );
    }
    // These need the types that --type gives.
    for (built, expected) in [
        ("Pair(1, v.s)", of_pair("a String", "Nat")),
        ("Cons { head: \"a\", tail: v.ns }", of_tail("List<Nat>", "List<String>")),
        (
            "Cons { head: \"a\", ..Cons { head: 1, tail: v.ns } }",
            of_tail("List<Nat>", "List<String>"),
        ),
    ] {
        let e = typed(GENERIC, "", &format!("#values.map(|v| {})", built), Some("V")).unwrap_err();
        assert!(
            e.starts_with("before any value") && e.contains(&expected),
            "{}: {}",
            built,
            e
        );
    }
}

#[test]
fn typed_the_type_of_a_generic_constructor_is_known_to_what_is_done_with_it() {
    for (text, expected) in [
        (
            "[Some(1), Some(\"a\")]",
            "a value of Option<Nat> and a value of Option<String>",
        ),
        (
            "Some(1) == Some(\"a\")",
            "== is given a value of Option<Nat> and a value of Option<String>",
        ),
        (
            "if true then Some(1) else Some(\"a\") endif",
            "The branches give a value of Option<Nat>",
        ),
        (
            "Some(v.n) == Some(v.f)",
            "values that hold a Nat and a Float in the same place",
        ),
        (
            "Some(v.n) == Some(2.5)",
            "values that hold a Nat and a Float in the same place",
        ),
        (
            "Some(v.f) == Some(1)",
            "values that hold a Float and a Nat in the same place",
        ),
        ("Pair(1, 2).0 + v.f", "+ is given a Nat and a Float"),
        ("Pair(v.n, 2.5).0 + v.n", "+ is given a Float and a Nat"),
        ("Pair(v.n, 2).0.len()", "has no method len"),
        (
            "V { p: Pair(1, 2.5), ..v }",
            "given a value of Pair<Float>, which does not fit its type, Pair<Nat>",
        ),
    ] {
        let e = typed(GENERIC, "", &format!("#values.map(|v| {})", text), Some("V")).unwrap_err();
        assert!(
            e.starts_with("before any value") && e.contains(expected),
            "{}: {}",
            text,
            e
        );
    }
}

#[test]
fn typed_a_generic_constructor_whose_parts_agree_is_built() {
    for built in [
        // Numbers join, as they do in the check of a value.
        "Pair(1, 2.5)",
        "Pair(five, 2.5)",
        "Pair(v.n, v.f)",
        "Pair(Some(v.n), Some(2.5))",
        "Pair([v.n], [2.5])",
        "[Some(v.n), Some(v.f)]",
        "[Some(v.n), Some(2.5)]",
        "[Two(v.n, v.f), Two(v.f, v.n)]",
        "[v.p, Pair(1, 2.5)]",
        // What nothing fixes gives way.
        "Pair(None, Some(1))",
        "Pair(Some(1), None)",
        "Pair(null, Some(1))",
        "Pair(None, None)",
        "Pair([], [\"a\"])",
        "Pair([], [])",
        "Pair(Two(None, 1), Two(Some(\"a\"), 1))",
        "[None, Some(1)]",
        "[v.ns, Nil]",
        "Node(1, [Leaf, Node(2, [])])",
        "V { o: None, ns: Nil, p: Pair(1, 2), ..v }",
        // The parameter of a field that is replaced is free to change.
        "Box { of: \"a\", ..Box { of: 1 } }",
        "Cons { head: 7, ..v.ns }",
        // Two parameters need not agree, nor two values of one constructor.
        "Two(1, \"a\")",
        "Two(Some(1), Some(\"a\"))",
        "Pair({ a: 1, b: \"b\" }, { b: \"b\", a: 1 })",
        "Some(v.n) == Some(1)",
        "None == Some(1)",
        "Pair(v.n, 2).0 + v.n",
        "Pair(1, 2).0 + v.n",
    ] {
        for type_text in [None, Some("V")] {
            let text = format!("#values.map(|v| {})", built);
            if let Err(e) = typed(GENERIC, GENERIC_INPUT, &text, type_text) {
                panic!("{} failed: {}", text, e);
            }
        }
    }
}

#[test]
fn typed_parts_that_only_the_data_shows_to_disagree_are_refused_as_the_query_runs() {
    let elements = |this: &str, other: &str| {
        format!(
            "An array's elements must have a common type, but this is a value of {this} and another is a value of \
             {other}"
        )
    };
    for (built, expected) in [
        (
            "Pair(1, v.s)",
            "The argument other of Pair is given a String, which does not fit its type, Nat (".to_string(),
        ),
        (
            "Tri(None, Some(v.n), Some(v.s))",
            "Argument 3 of Tri is given a value of Option<String>, which does not fit its type, Option<Nat> ("
                .to_string(),
        ),
        (
            "Same[v.n, v.s]",
            "An element of Same is given a String, which does not fit its type, Nat (".to_string(),
        ),
        (
            "Cons { head: \"a\", tail: v.ns }",
            "The field tail of Cons is given a value of List<Nat>, which does not fit its type, List<String> ("
                .to_string(),
        ),
        (
            "Cons { head: \"a\", ..v.ns }",
            "The field tail of Cons is given a value of List<Nat>, which does not fit its type, List<String> ("
                .to_string(),
        ),
        (
            "Node(v.n, [Leaf, Node(v.s, [])])",
            "Argument 2 of Node is given a value of [Tree<String>], which does not fit its type, [Tree<Nat>] ("
                .to_string(),
        ),
        ("[Some(v.n), Some(v.s)]", elements("Option<String>", "Option<Nat>")),
        ("[{ a: v.n }, { a: v.s }]", elements("{ a: String }", "{ a: Nat }")),
        ("[[v.n], [], [v.s]]", elements("[String]", "[Nat]")),
        ("[v, v.p]", elements("Pair<Nat>", "V")),
        (
            "[1, 2].iter().map(|x| if x == 1 then v.o else Some(v.s) endif).collect().len()",
            elements("Option<String>", "Option<Nat>"),
        ),
    ] {
        let e = typed(GENERIC, GENERIC_INPUT, &format!("#values.map(|v| {})", built), None).unwrap_err();
        assert!(e.contains(&expected), "{}: {}", built, e);
    }
}

#[test]
fn typed_the_numbers_of_a_built_value_have_the_kinds_that_its_type_gives_them() {
    for (text, expected) in [
        ("Pair(v.n, v.f).0 + 0.5", Ok("1.5;")),
        ("{ a: v.f }.a + 0.5", Ok("2.5;")),
        ("Two(v.n, v.f).0 + v.n", Ok("2;")),
        ("[Pair(v.n, 2), Pair(2, v.f)][0].0 + 0.5", Ok("1.5;")),
        ("Pair(v.n, 2.5).0 + v.n", Err("1 is a Float and is combined with a Nat")),
        ("Some(v.n) == Some(v.f)", Err("1 is a Nat and is compared with a Float")),
    ] {
        let found = typed(GENERIC, GENERIC_INPUT, &format!("#values.map(|v| {})", text), None);
        match (&found, expected) {
            (Ok(found), Ok(expected)) => assert_eq!(found.trim(), expected, "{}", text),
            (Err(e), Err(expected)) => assert!(e.contains(expected), "{}: {}", text, e),
            _ => panic!("{} gave {:?}", text, found),
        }
    }
}

#[test]
fn typed_an_update_settles_the_type_of_what_it_changes() {
    let unfit = |new: &str, at: &str| {
        Err(format!(
            "The new value is {new}, which does not fit where it goes, which is of type {at}"
        ))
    };
    let first = "Pair(None, None).update(|w| w.0 = Some(1))";
    for (text, expected) in [
        (
            "Pair(1, 2).update(|w| w.other = 2.5)".to_string(),
            unfit("a Float", "Nat"),
        ),
        ("{ a: 1 }.update(|w| w.a = \"x\")".to_string(), unfit("a String", "Nat")),
        (
            format!("{first}.update(|w| w.other = Some(\"a\"))"),
            unfit("a value of Option<String>", "Option<Nat>"),
        ),
        (
            format!("{first}.update(|w| w.other = Some(2))"),
            Ok("Pair(Some(1), Some(2));".to_string()),
        ),
        // The type is settled through every kind of value that is on the path.
        (
            "{ l: [Box { of: [] }, Box { of: [] }] }.update(|w| w.l[0].of = [1]).update(|w| w.l[1].of = [\"a\"])"
                .to_string(),
            unfit("an array", "[Nat]"),
        ),
        // The new value is read by the type that it brought, and not as if nothing were known of it.
        (
            "Pair(None, None).update(|w| w.0 = Some(v.f)).0.unwrap_or(0.5) + 0.5".to_string(),
            Ok("2.5;".to_string()),
        ),
        // The Option that a method gives is as one that is written.
        (
            "[v.n].first().update(|w| w.0 = \"a\")".to_string(),
            unfit("a String", "Nat"),
        ),
    ] {
        let found = typed(GENERIC, GENERIC_INPUT, &format!("#values.map(|v| {})", text), None);
        match (&found, &expected) {
            (Ok(found), Ok(expected)) => assert_eq!(found.trim(), expected, "{}", text),
            (Err(e), Err(expected)) => assert!(e.contains(expected), "{}: {}", text, e),
            _ => panic!("{} gave {:?}", text, found),
        }
    }
    // A value from the data that leaves a type open is settled in the same way.
    let opened = "Pair(None, None);";
    let text = "#values.map(|v| v.update(|w| w.0 = Some(\"a\")).update(|w| w.other = Some(1)))";
    let e = typed(GENERIC, opened, text, None).unwrap_err();
    assert!(e.contains("is of type Option<String>"), "{}", e);
}

#[test]
fn typed_an_update_must_agree_with_itself_about_an_open_type() {
    let types = "enum Two<A, B> = Two(A, B);\n\
                 enum E<T> = E({ a: T, b: T });\n\
                 enum D<T> = D(both: Two<T, T>);\n\
                 enum L<T> = L[Two<T, T>];\n\
                 enum R<T> = R { of: [{ a: T, b: { c: T } }] };\n\
                 enum Box<T> = Box { of: T };";
    let text = |place: &str, path: &str, new: &str| format!("#values.map(|v| {place}.update(|w| w{path} = {new}))");
    for (place, path, new, expected) in [
        (
            "E({ a: None, b: None })",
            ".0",
            "{ a: Some(1), b: Some(X) }",
            "Argument 1 of E is given a value of { a: Option<Nat>, b: Option<String> }, \
             which does not fit its type, { a: Option<Nat>, b: Option<Nat> }",
        ),
        (
            "D(Two(None, None))",
            ".both",
            "Two(Some(1), Some(X))",
            "The argument both of D is given a value of Two<Option<Nat>, Option<String>>",
        ),
        (
            "L[Two([], [])]",
            "[0]",
            "Two([1], [X])",
            "An element of L is given a value of Two<[Nat], [String]>",
        ),
        (
            "R { of: [{ a: [], b: { c: [] } }] }",
            ".of[0]",
            "{ a: [1], b: { c: [X] } }",
            "The field of of R is given a value of [{ a: [Nat], b: { c: [String] } }]",
        ),
        (
            "Box { of: D(Two(None, None)) }",
            ".of.both",
            "Two(Some(1), Some(X))",
            "The argument both of D is given",
        ),
    ] {
        let query = |x: &str| text(place, path, &new.replace('X', x));
        let e = typed(types, "E({ a: 1, b: 1 });", &query("\"x\""), None).unwrap_err();
        assert!(e.contains(expected), "{}: {}", query("\"x\""), e);
        for agreeing in ["2", "2.5"] {
            if let Err(e) = typed(types, "E({ a: 1, b: 1 });", &query(agreeing), None) {
                panic!("{} was refused: {}", query(agreeing), e);
            }
        }
    }
    // The same holds for a value from the data.
    let query = "#values.map(|v| v.update(|w| w.0 = { a: Some(1), b: Some(\"x\") }))";
    let e = typed(types, "E({ a: None, b: None });", query, None).unwrap_err();
    assert!(e.contains("Argument 1 of E is given"), "{}", e);
}

#[test]
fn typed_a_type_that_is_not_known_stops_the_query_only_where_it_matters() {
    // The type of the input, which holds the type of this twice, has more nodes than the limit on what is inferred.
    let mut large = "1".to_string();
    for _ in 0..12 {
        large = format!("Two({large}, {large})");
    }
    let input = format!("Two(Pair({large}, {large}), Box {{ of: {large} }});");
    for (text, expected) in [
        (
            "Pair(v.0.0, v.0.other)",
            Some("the parts of Pair agree with each other"),
        ),
        (
            "Same[v.0.0, v.0.other]",
            Some("the parts of Same agree with each other"),
        ),
        (
            "[v.0.0, v.0.other]",
            Some("the elements of this array have a common type"),
        ),
        (
            "v.update(|w| w.0.0 = v.0.other)",
            Some("the new value fits where it goes"),
        ),
        (
            "v.update(|w| w.0.0.0 = v.0.0.0)",
            Some("the new value fits where it goes"),
        ),
        ("Box { of: v.0.0 }.of == v.0.0", Some("1 is a Float or a whole number")),
        (
            "Two(v.0.0, v.0.other).0 == v.0.0",
            Some("1 is a Float or a whole number"),
        ),
        ("[v.0.0].len()", None),
        (
            "v.update(|w| w.1.of = v.1.of).1.of",
            Some("the new value fits where it goes"),
        ),
        ("Pair(None, Some(1))", None),
    ] {
        let found = typed(GENERIC, &input, &format!("#values.map(|v| {})", text), None);
        match (found, expected) {
            (Ok(_), None) => {}
            (Err(e), Some(expected)) => {
                assert!(
                    e.contains(&format!("Cannot tell whether {}", expected)),
                    "{}: {}",
                    text,
                    e
                )
            }
            (Ok(_), Some(_)) => panic!("{} was not stopped", text),
            (Err(e), None) => panic!("{} was stopped: {}", text, e),
        }
    }
    // What is known is still compared.
    let e = typed(GENERIC, &input, "#values.map(|v| Pair(v.0.0, 1))", None).unwrap_err();
    assert!(e.contains("does not fit its type, Two<_, _>"), "{}", e);
}

#[test]
fn typed_every_use_of_a_type_that_is_not_known_is_compared() {
    // The large part makes the type of the whole too large to work out, so that nothing is known of the small ones.
    let mut large = "1".to_string();
    for _ in 0..13 {
        large = format!("Two({large}, {large})");
    }
    let types = "enum Two<A, B> = Two(A, B);\n\
                 enum E<T> = E({ a: T, b: T });\n\
                 enum D<T> = D(Two<T, T>);\n\
                 enum F<T> = F { p: T, q?: [T] };\n\
                 enum List<T> = Nil, Cons { head: T, tail: List<T> };\n\
                 enum Box<T> = Empty, Box { of: T };\n\
                 enum W<A, B, C, G> = W { n: A, s: B, big: C, e: G };";
    let input = format!(
        "W {{ n: Box {{ of: 1 }}, s: Box {{ of: \"a\" }}, big: {large}, \
         e: E({{ a: Box {{ of: 1 }}, b: Box {{ of: 2 }} }}) }};"
    );
    for (text, told) in [
        // One part can use the type parameter twice.
        ("E({ a: v.n, b: v.s })", false),
        ("D(Two(v.n, v.s))", false),
        ("v.e.update(|w| w.0.a = Box { of: \"x\" })", false),
        ("v.e.update(|w| w.0.a.of = \"x\")", false),
        ("v.e.update(|w| w.0.a = v.s)", false),
        // One value is not taken to agree with itself, so that the order of the elements makes no difference.
        ("[v.n, v.n]", false),
        ("[v.n, v.n, Empty]", false),
        ("[v.n, Empty, v.n]", false),
        ("[Empty, v.n, v.n]", false),
        ("[Empty, v.n]", true),
        ("[v.n, Empty]", true),
        // The new value replaces both of the uses, but may not be of the type that they had.
        ("v.e.update(|w| w.0 = { a: Box { of: 1 }, b: Box { of: 2 } })", false),
        // What nothing fixes says nothing that could disagree.
        ("Cons { head: v.n, tail: Nil }", true),
        ("[None, Some(v.n)]", true),
        ("E({ a: None, b: Some(v.n) })", true),
        ("F { p: v.n, q: [] }", true),
        // What was not changed is not compared with itself.
        ("{ x: 1, e: v.e }.update(|w| w.x = 2)", true),
        ("Two(1, v.e).update(|w| w.0 = 2)", true),
    ] {
        let found = typed(types, &input, &format!("#values.map(|v| {})", text), None);
        match (found, told) {
            (Ok(_), true) => {}
            (Err(e), false) => assert!(e.contains("Cannot tell whether"), "{}: {}", text, e),
            (found, _) => panic!("{} gave {:?}", text, found),
        }
    }
}

#[test]
fn an_update_deep_in_a_type_that_grows_does_not_double_the_work_at_each_level() {
    crate::test_support::on_a_main_sized_stack(|| {
        // The type of each level has that of the one above it twice.
        let types = "enum E<T> = Stop, Step(E<{ a: T, b: T }>, n: Nat);";
        let depth = 60;
        let value = format!("{}Stop{}", "Step(".repeat(depth), ", 1)".repeat(depth));
        let place = ".0".repeat(depth - 1);
        for (path, new, last) in [
            (".n", "7", "Step(Stop, 7)"),
            (".0", "Step(Stop, 3)", "Step(Step(Stop, 3), 1)"),
        ] {
            let text = format!("#values.map(|v| {}.update(|w| w{}{} = {}))", value, place, path, new);
            let found = typed(types, "1;", &text, None).expect("the update fits");
            assert!(found.contains(last), "{}", found);
        }
    });
}

#[test]
fn a_value_whose_type_is_too_large_gives_what_it_gives_otherwise_or_cannot_tell() {
    let mut large = "1".to_string();
    for _ in 0..13 {
        large = format!("Two({large}, {large})");
    }
    let types = "enum Two<A, B> = Two(A, B);\n\
                 enum Pair<T> = Pair(T, other: T);\n\
                 enum Box<T> = Empty, Box { of: T };\n\
                 enum C = C { x: Box<Nat> }, K(Box<Nat>), A[Box<Nat>];\n\
                 enum W<P, Q, F, G> = W { p: P, q: Q, f: F, n: Nat, big: G };";
    let input = |big: &str| {
        format!(
            "W {{ p: Pair(Empty, Box {{ of: 1 }}), q: Pair(Empty, Box {{ of: \"a\" }}), \
             f: [1, 2.5], n: 1, big: {big} }};"
        )
    };
    let (small, large) = (input("1"), input(&large));
    // What each gives if the type is small, or `None` if it is refused. With the large one, the query is stopped.
    for (text, expected) in [
        // The `1` is a Float, which its text does not tell.
        ("v.f[0] / 2", Some("0.5")),
        ("v.f[0] + 1", Some("2.0")),
        ("-v.f[0]", Some("-1.0")),
        ("v.f[0] < 1.5", Some("true")),
        ("[v.f[0], 2.5]", Some("[1, 2.5]")),
        ("if true then v.f[0] else 2.5 endif", Some("1")),
        ("v.f[0] == v.n", None),
        ("[v.f[0], v.n]", None),
        // The type of an `Empty` may be fixed by what is beside it in the data.
        ("[v.p.0, v.q.0]", None),
        ("Pair(v.p.0, v.q.0)", None),
        ("C { x: v.p.0 }", Some("C { x: Empty }")),
        ("C { x: v.q.0 }", None),
        ("K(v.q.0)", None),
        ("A[v.q.0]", None),
        ("{ x: Box { of: 1 } }.update(|w| w.x = v.q.0)", None),
        ("K(Empty).update(|w| w.0 = v.q.0)", None),
        ("v.p.update(|w| w.other.of = 2)", Some("Pair(Empty, Box { of: 2 })")),
        ("v.update(|w| w.p = v.q).n", None),
    ] {
        let query = format!("#values.map(|v| {})", text);
        match (typed(types, &small, &query, None), expected) {
            (Ok(found), Some(expected)) => assert_eq!(found.trim(), format!("{};", expected), "{}", text),
            (Err(e), None) => assert!(!e.contains("Cannot tell whether"), "{}: {}", text, e),
            (found, _) => panic!("{} gave {:?}", text, found),
        }
        let e = typed(types, &large, &query, None).expect_err(text);
        assert!(e.contains("Cannot tell whether"), "{}: {}", text, e);
    }
    // These do not depend on what is not known.
    for (text, expected) in [
        ("v.f[1] / 2", "1.25"),
        ("v.n / 2", "0"),
        ("v.f", "[1, 2.5]"),
        ("[v.f[0]].len()", "1"),
        ("v.update(|w| w.n = 2).n", "2"),
        ("K(Empty).update(|w| w.0 = Box { of: 2 })", "K(Box { of: 2 })"),
        // A cast gives a number its type, even if the text does not change.
        ("v.f[0] as Nat", "1"),
        ("(v.f[0] as Nat) / 2", "0"),
        ("(v.f[0] as Float) / 2", "0.5"),
        ("(v.f[0] as Nat) == v.n", "true"),
        ("[v.f[0] as Nat, v.n]", "[1, 1]"),
    ] {
        for input in [&small, &large] {
            let found = typed(types, input, &format!("#values.map(|v| {})", text), None).expect(text);
            assert_eq!(found.trim(), format!("{};", expected), "{}", text);
        }
    }
    // A value that is not of an enum is no different.
    let input = format!("{{ f: [1, 2.5], big: {} }};", large.trim_end_matches(';'));
    let e = typed(types, &input, "#values.map(|v| v.f[0] / 2)", None).unwrap_err();
    assert!(
        e.contains("Cannot tell whether 1 is a Float or a whole number"),
        "{}",
        e
    );
}

#[test]
fn a_whole_number_is_exact_as_a_float() {
    let types = "enum N = N { n: Nat, m: Nat, i: Int, f: Float };";
    // The first is not held exactly by an `f64`, which would make it the second.
    let input = "N { n: 9007199254740993, m: 9007199254740992, i: -9007199254740993, f: 9007199254740993 };";
    for (text, expected) in [
        ("v.n as Float", "9007199254740993.0"),
        ("v.i as Float", "-9007199254740993.0"),
        ("(v.n as Float) as Nat", "9007199254740993"),
        ("v.f == v.n as Float", "true"),
        ("v.f == v.m as Float", "false"),
        ("(v.n as Float) == (v.m as Float)", "false"),
        ("v.f == 9007199254740993", "true"),
        ("v.f == 9007199254740992", "false"),
        ("v.f > 9007199254740992", "true"),
        // Arithmetic is that of an `f64`, as it is for any other Float.
        ("(v.n as Float) + 0.0", "9007199254740992.0"),
    ] {
        for type_name in [None, Some("N")] {
            let found = typed(types, input, &format!("#values.map(|v| {})", text), type_name).expect(text);
            assert_eq!(found.trim(), format!("{};", expected), "{}", text);
        }
    }
}

#[test]
fn a_number_too_large_for_arithmetic_is_an_error_at_that_number() {
    let large = format!("1{}", "0".repeat(400));
    let types = "enum N = N { n: Nat, f: Float };";
    let run = |f: &str, text: &str| {
        let query = format!("#values.map(|v| {})", text);
        typed(types, &format!("N {{ n: {}, f: {} }};", large, f), &query, None)
    };
    for literal in [large.clone(), format!("{}.0", large)] {
        for text in [format!("v.f + {}", literal), format!("{} + v.f", literal)] {
            let e = run("1.5", &text).unwrap_err();
            assert!(e.contains("too large to be a Float (<query>"), "{}", e);
        }
        let found = run("1.5", &format!("v.f < {}", literal)).expect("a comparison is exact");
        assert_eq!(found.trim(), "true;");
    }
    let e = run("1.5", "1.5 + (v.n as Float)").unwrap_err();
    assert!(e.contains("too large to be a Float") && !e.contains("<query>"), "{}", e);
    assert!(run(&large, "v.f == v.n as Float")
        .expect("both are exact")
        .contains("true"));
}

#[test]
fn a_where_is_not_stopped_by_a_type_that_is_too_large() {
    let mut large = "1".to_string();
    for _ in 0..13 {
        large = format!("Two({large}, {large})");
    }
    let types = "enum Two<A, B> = Two(A, B); enum Pair<T> = Pair(T, other: T) where self == Pair(self.0, other);";
    let found = typed(types, &format!("Pair({large}, {large});"), "#values.count()", None);
    assert_eq!(found.expect("the clause holds").trim(), "1;");
}

#[test]
fn typed_values_that_share_their_parts_do_not_double_the_work_at_each_level() {
    crate::test_support::on_a_main_sized_stack(|| {
        for (built, last) in [
            ("Two(x, x)", "x"),
            ("Pair(Two(x, x), Two(x, x))", "x == x"),
            ("Two([x, x], x)", "[x, x, 1]"),
            ("Two(x, x)", "x.0"),
            ("Two({ a: x, b: x }, x)", "x.0.a"),
        ] {
            let mut text = last.to_string();
            for _ in 0..40 {
                text = format!("match {} with x => {} endmatch", built, text);
            }
            // There are no values, so that only the check is run, and the last of them is refused.
            let result = typed(GENERIC, "", &format!("#values.map(|x| {})", text), Some("V"));
            assert_eq!(result.is_err(), last.ends_with("1]"), "{:?}", result);
        }
        // Two values that are built alike have types that are equal but are not shared with each other.
        for last in [
            "x == y",
            "[x, y]",
            "[x].contains(y)",
            "Pair(x, y).other",
            "if true then x else y endif",
            "(if true then x else y endif).0",
            "x.update(|w| w.0 = y.0)",
        ] {
            let mut text = last.to_string();
            for name in ["y", "x"] {
                for level in (0..40).rev() {
                    let built = if level == 0 {
                        "v.n".to_string()
                    } else {
                        format!("Two({0}, {0})", name)
                    };
                    text = format!("match {} with {} => {} endmatch", built, name, text);
                }
            }
            let result = typed(GENERIC, "", &format!("#values.map(|v| {})", text), Some("V"));
            assert!(result.is_ok(), "{}: {:?}", last, result);
        }
    });
}

#[test]
fn an_untyped_update_leaves_no_type_that_is_not_right() {
    for text in [
        "[1].get(0).update(|o| o.0 = 1.5).unwrap_or(0) / 2",
        "#values.next().update(|o| o.0 = 1.5).unwrap_or(0) / 2",
    ] {
        assert_eq!(ok("1;", text).trim(), "0.75;", "{}", text);
    }
}

#[test]
fn a_whole_number_in_a_float_field_is_not_an_index_or_a_count() {
    let types = "enum Pair<T> = Pair(T, other: T);\nenum V = V { n: Nat, x: Float };";
    let run = |text: &str| typed(types, "V { n: 1, x: 2 };", &format!("#values.map(|v| {})", text), None);
    for number in ["v.x", "Pair(v.n, v.x).0"] {
        for text in [
            format!("[1, 2, 3][{}]", number),
            format!("[1, 2, 3].get({})", number),
            format!("[1, 2, 3].iter().take({}).collect()", number),
            format!("Date@\"2026-01-01\".add_days({})", number),
        ] {
            let e = run(&text).unwrap_err();
            assert!(e.contains("and this is a Float"), "{}: {}", text, e);
        }
    }
    assert_eq!(run("[1, 2, 3][v.x as Nat]").unwrap().trim(), "3;");
    assert_eq!(
        run("Date@\"2026-01-01\".add_days(v.n)").unwrap().trim(),
        "Date@\"2026-01-02\";"
    );
}

#[test]
fn branches_whose_numbers_differ_inside_are_refused() {
    let types = "enum V = V { n: Nat, x: Float, s: String };";
    // There are no values, so that only the check before the run is made.
    let run = |text: &str| typed(types, "", &format!("#values.map(|v| {})", text), Some("V"));
    for (a, b) in [
        ("[v.n]", "[2.5]"),
        ("[v.n]", "[v.x]"),
        ("[1]", "[v.x]"),
        ("Some(v.n)", "Some(v.x)"),
        ("{ a: v.n }", "{ a: v.x }"),
    ] {
        let e = run(&format!("if true then {} else {} endif", a, b)).unwrap_err();
        assert!(e.contains("The branches give") && e.contains("no common type"), "{}", e);
        let e = run(&format!("match v.n {{ 1 => {}, _ => {} }}", a, b)).unwrap_err();
        assert!(e.contains("The arms give") && e.contains("no common type"), "{}", e);
    }
    for (a, b) in [
        ("1", "v.x"),
        ("[v.n]", "[1]"),
        ("[]", "[v.x]"),
        ("null", "Some(v.x)"),
        ("None", "null"),
    ] {
        run(&format!("if true then {} else {} endif", a, b)).unwrap_or_else(|e| panic!("{} and {}: {}", a, b, e));
    }
}

#[test]
fn null_has_the_type_of_none_before_the_query_runs() {
    for none in ["None", "null"] {
        let text = format!(
            "#values.map(|v| Pair(Pair({}, Some(1)), Pair(Some(\"a\"), Some(\"a\"))))",
            none
        );
        let e = typed(GENERIC, "", &text, Some("V")).unwrap_err();
        assert!(e.contains("does not fit its type"), "{}", e);
    }
}

#[test]
fn a_const_in_a_value_whose_type_is_too_large_does_not_tell_its_kind() {
    let mut large = "1".to_string();
    for _ in 0..13 {
        large = format!("Two({large}, {large})");
    }
    let types = "const one: Nat = 1;\nconst half: Float = 0.5;\n\
                 enum Two<A, B> = Two(A, B);\nenum C<F, G> = C { f: F, big: G };";
    let options = crate::CheckOptions {
        allow_refs: true,
        ..Default::default()
    };
    let run = |big: &str, text: &str| {
        let input = format!("C {{ f: [one, 2.5, half], big: {} }};", big);
        typed_with(types, &input, &format!("#values.map(|v| {})", text), None, &options)
    };
    // The const is a Float here, because of the `2.5` beside it.
    assert_eq!(run("1", "v.f[0] / 2").unwrap().trim(), "0.5;");
    let e = run(&large, "v.f[0] / 2").unwrap_err();
    assert!(e.contains("Cannot tell whether 1 is a Float"), "{}", e);
    for (text, expected) in [("v.f[0]", "one;"), ("v.f[2] / 2", "0.25;"), ("one / 2", "0;")] {
        for big in ["1", &large] {
            assert_eq!(run(big, text).unwrap().trim(), expected, "{}", text);
        }
    }
}

#[test]
fn a_where_cannot_build_a_generic_constructor_whose_parts_disagree() {
    let types = |clause: &str| {
        format!(
            "enum May<T> = No, Yes(T); enum Pair<T> = Pair(T, other: T) where {};",
            clause
        )
    };
    for clause in ["Yes(1) != Yes(\"a\")", "self != Pair(self.0, 1)"] {
        assert_eq!(types_errors(&types(clause)).len(), 1, "{}", clause);
    }
    for clause in [
        "self == Pair(other, self.0)",
        "Yes(other) != No",
        "Pair(1, 2) != Pair(2, 1)",
    ] {
        assert_eq!(types_errors(&types(clause)), Vec::<String>::new(), "{}", clause);
    }
}

#[test]
fn typed_an_argument_that_is_not_optional_must_be_given() {
    let types = "enum E = E(a?: Nat, b: Nat, c?: Nat);";
    for (built, expected) in [("E(b: 2).a", "0;"), ("E(1, 2).c", "0;"), ("E(1, c: 3, b: 2).b", "2;")] {
        assert_eq!(
            typed_ok(types, "1;", &format!("#values.map(|v| {})", built)),
            expected,
            "{}",
            built
        );
    }
    for built in ["E()", "E(1)", "E(a: 1, c: 3)", "[E(1, 2), E(1)]"] {
        let e = typed_err(types, "1;", &format!("#values.map(|v| {})", built));
        assert!(
            e.starts_with("before any value") && e.contains("Missing argument b in E"),
            "{}: {}",
            built,
            e
        );
    }
}

#[test]
fn typed_a_value_must_give_the_arguments_that_are_not_optional() {
    let e = typed_err("enum E = E(a?: Nat, b: Nat);", "E(1);", "#values.map(|e| e.a)");
    assert!(e.contains("Missing argument b in E"), "{}", e);
}

#[test]
fn a_where_must_give_the_arguments_that_are_not_optional() {
    let found = types_errors("enum Pt = Pt(x: Nat, y: Nat); enum E = E(p: Pt) where p != Pt(1);");
    assert!(found[0].contains("Missing argument y in Pt"), "{:?}", found);
}

const SERVER: &str = "enum Server = Server { host: String, port?: Nat, tags?: [String], at?: { x: Nat, y: Nat } };\n\
                      enum Holder = Holder { server?: Server };";

#[test]
fn a_field_that_is_left_out_cannot_be_read_without_the_types() {
    let input = "Server { host: \"a\" };";
    for text in ["#values.map(|s| s.port)", "#values.map(|s| s.update(|s| s.port = 1))"] {
        let e = err(input, text);
        assert!(
            e.contains(
                "This Server does not give port, and without the types it cannot be known whether it is left to its \
                 default; supply the types"
            ),
            "{}: {}",
            text,
            e
        );
    }
    let e = err(input, "#values.filter_match(|Server { port, .. }| port)");
    assert!(e.contains("This Server does not give port"), "{}", e);
    // Only the text is there to compare, or to match.
    assert_eq!(
        ok(input, "#values.map(|s| s == Server { host: \"a\", port: 0 })"),
        "false;"
    );
    assert_eq!(ok(input, "#values.filter_match(|Server { host }| host)"), "\"a\";");
    // A bare record has no optional fields.
    let e = err("{ host: \"a\" };", "#values.map(|s| s.port)");
    assert!(e.contains("This record has no field port"), "{}", e);
}

#[test]
fn typed_a_field_that_is_left_out_is_its_default() {
    let input = "Server { host: \"a\" };";
    for (text, expected) in [
        ("s.port", "0;"),
        ("s.tags.len()", "0;"),
        ("s.at.y", "0;"),
        ("Server { host: \"b\" }.port", "0;"),
        ("Holder {}.server.port", "0;"),
        // It is still left out where the value is written.
        ("s", "Server { host: \"a\" };"),
        ("Server { host: \"b\", ..s }", "Server { host: \"b\" };"),
        ("Holder { server: s }", "Holder { server: Server { host: \"a\" } };"),
    ] {
        let text = format!("#values.map(|s| {})", text);
        assert_eq!(typed_ok(SERVER, input, &text), expected, "{}", text);
    }
}

#[test]
fn typed_an_update_adds_a_field_that_is_left_out() {
    let input = "Server { host: \"a\" };";
    for (path, expected) in [
        ("s.port = 8", "Server { host: \"a\", port: 8 };"),
        ("s.port += 1", "Server { host: \"a\", port: 1 };"),
        ("s.at.y = 2", "Server { host: \"a\", at: { x: 0, y: 2 } };"),
    ] {
        let text = format!("#values.map(|s| s.update(|s| {}))", path);
        assert_eq!(typed_ok(SERVER, input, &text), expected, "{}", path);
    }
    assert_eq!(
        typed_ok(SERVER, "Holder {};", "#values.map(|h| h.update(|h| h.server.port = 2))"),
        "Holder { server: Server { host: \"\", port: 2, tags: [], at: { x: 0, y: 0 } } };"
    );
    let e = typed_err(SERVER, input, "#values.map(|s| s.update(|s| s.port = \"x\"))");
    assert!(e.contains("does not fit where it goes, which is of type Nat"), "{}", e);
}

#[test]
fn typed_a_pattern_sees_a_field_that_is_left_out() {
    let input = "Server { host: \"a\" };";
    let text = "#values.filter_match(|Server { host, port, tags, at }| [port, at.x])";
    assert_eq!(typed_ok(SERVER, input, text), "[0, 0];");
    let text = "#values.map(|s| matches!(s, Server { port: 0, .. }))";
    assert_eq!(typed_ok(SERVER, input, text), "true;");
    let e = typed_err(SERVER, input, "#values.filter_match(|Server { host, port, at }| port)");
    assert!(
        e.contains("This has the field tags, which the pattern does not mention; add .. to ignore it"),
        "{}",
        e
    );
}

#[test]
fn typed_a_field_that_is_left_out_equals_its_default() {
    let input = "Server { host: \"a\" };";
    for (other, expected) in [
        ("Server { host: \"a\" }", "true;"),
        ("Server { port: 0, host: \"a\" }", "true;"),
        ("Server { host: \"a\", tags: [], at: { y: 0, x: 0 } }", "true;"),
        ("Server { host: \"a\", port: 1 }", "false;"),
        ("Server { host: \"b\" }", "false;"),
    ] {
        for text in [format!("s == {}", other), format!("{} == s", other)] {
            let text = format!("#values.map(|s| {})", text);
            assert_eq!(typed_ok(SERVER, input, &text), expected, "{}", text);
        }
    }
    // Each side leaves out a field that the other gives.
    let text = "#values.map(|s| s == Server { host: \"a\", tags: [] })";
    assert_eq!(typed_ok(SERVER, "Server { host: \"a\", port: 0 };", text), "true;");
}

#[test]
fn typed_a_value_that_leaves_out_a_field_fits_its_type() {
    let types = "enum Server = Server { host: String, port?: Nat };\nenum H = H { all: [Server] };";
    let input = "H { all: [] };";
    let text = "#values.map(|h| h.update(|h| h.all = [Server { host: \"a\" }]))";
    assert_eq!(typed_ok(types, input, text), "H { all: [Server { host: \"a\" }] };");
    let text = "#values.map(|h| h.update(|h| h.all = [Server { port: 1 }]))";
    let e = typed_err(types, input, text);
    assert!(e.contains("Missing field host in Server"), "{}", e);
}

#[test]
fn a_field_that_is_left_out_counts_as_a_node_of_the_walk() {
    // With the factor 1 the walk may visit as many values as there are nodes, so the default leaves must be counted.
    let types = "enum Node = Leaf, Branch { left?: Node, right?: Node };";
    let walk = "#values.walk_match(|Branch { left, right }| [left, right]).count()";
    for input in [
        "Branch {};",
        "Branch { right: Leaf };",
        "Branch { left: Leaf, right: Leaf };",
    ] {
        let count = with_walk_factor(1, || typed(types, input, walk, Some("Node")));
        assert_eq!(count.unwrap(), "3;", "{}", input);
    }
}

#[test]
fn a_where_reads_a_field_that_is_left_out() {
    let types = "enum S = S { host: String, port?: Nat } where port < 10 and self.port != 5;";
    assert_eq!(
        validation(types, "[S { host: \"a\" }, S { host: \"a\", port: 9 }];"),
        ""
    );
    assert!(validation(types, "S { host: \"a\", port: 5 };").contains("S fails its where clause"));
    let types = "enum S = S { lo?: Nat, hi: Nat } where lo < hi;";
    let found = validation(types, "S { hi: 0 };");
    assert!(found.contains("lo < hi, with lo = 0, hi = 0"), "{}", found);
}

#[test]
fn a_where_cannot_build_a_constructor_that_is_not_as_it_is_declared() {
    let found = types_errors("enum Pt = Pt(Nat, Nat); enum E = E(p: Pt) where p != Pt(1);");
    assert!(
        found[0].contains("Constructor Pt takes 2 value(s) but has 1"),
        "{:?}",
        found
    );
}

#[test]
fn long_chains_are_limited_as_nesting_is() {
    crate::test_support::on_a_main_sized_stack(|| {
        for chain in [
            format!("1{}", " + 1".repeat(300)),
            format!("v{}", ".x".repeat(300)),
            format!("v{}", "[0]".repeat(300)),
            format!("v{}", " as Nat".repeat(300)),
        ] {
            let e = err("0;", &format!("#values.map(|v| {})", chain));
            assert!(
                e.starts_with("before any value") && e.contains("nested more than"),
                "{}",
                e
            );
        }
        // A chain within the limit is fine.
        assert_eq!(ok("0;", &format!("#values.map(|v| v{})", " + 1".repeat(150))), "150;");
    });
}

#[test]
fn conditions_within_conditions_are_read_in_reasonable_time() {
    // Each level makes the first reading of its condition fail, which once doubled the work at every level.
    let mut e = "None".to_string();
    for _ in 0..40 {
        e = format!("if ({}) == None {{ None }} else {{ None }}", e);
    }
    let start = std::time::Instant::now();
    crate::test_support::on_a_main_sized_stack(move || {
        parser::parse_query(&format!("#values.map(|v| {})", e)).expect("the query parses");
    });
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "took {:?}",
        start.elapsed()
    );
}

// The types that the check infers for a value are kept, so that the arguments of a generic enum are known.

#[test]
fn the_arguments_that_the_check_infers_are_kept() {
    // The type `T` is a Float because of the second argument, so the first is one too.
    let types = "enum Pair<T> = Pair(T, T);";
    assert_eq!(typed_ok(types, "Pair(1, 2.5);", "#values.map(|p| p.0 > 0.5)"), "true;");
}

#[test]
fn a_part_of_an_option_of_a_float_is_a_float() {
    let types = "enum Holder<T> = Holder { a: T, b: Option<T> };";
    assert_eq!(
        typed_ok(
            types,
            "Holder { a: 1.5, b: Some(2) };",
            "#values.filter_map(|h| h.b).filter(|f| f > 1.5)"
        ),
        "2;"
    );
}

#[test]
fn a_bare_value_has_the_type_that_the_check_infers() {
    // The elements of an array are widened to Float together, so the Nat at its start is a Float.
    assert_eq!(typed_ok("", "[1, 2.5];", "#values.map(|a| a[0] > 0.5)"), "true;");
}

#[test]
fn a_type_that_is_given_still_wins() {
    let types = "enum Pair<T> = Pair(T, T);";
    let query = "#values.map(|p| p.0 > 0.5)";
    assert_eq!(
        typed(types, "Pair(1, 2);", query, Some("Pair<Float>")).unwrap(),
        "true;"
    );
    assert!(typed(types, "Pair(1, 2);", query, Some("Pair<Nat>")).is_err());
}

// The consts of the types, which a typed query may name in its expressions.

#[test]
fn a_typed_query_names_a_const() {
    assert_eq!(typed_ok(SHAPES, "Dot;", "#values.map(|s| origin)"), "T(a: 3);");
    assert_eq!(
        typed_ok(SHAPES, "Dot;", "#values.map(|s| origin.b)"),
        "Circle { r: 0.0 };"
    );
    assert_eq!(
        typed_ok(SHAPES, "origin; T(a: 4);", "#values.map(|t| t == origin)"),
        "true; false;"
    );
}

#[test]
fn a_generic_const_is_named_for_its_use() {
    let types = "enum Box<T> = Box(T);\nconst nothing<T>: Option<T> = None;";
    assert_eq!(
        typed_ok(types, "Box(1);", "#values.map(|b| nothing.is_none())"),
        "true;"
    );
}

#[test]
fn a_binding_hides_a_const_of_the_same_name() {
    assert_eq!(typed_ok(SHAPES, "Dot;", "#values.map(|origin| origin)"), "Dot;");
    assert_eq!(
        typed_ok(SHAPES, "Dot;", "#values.map(|s| match s { origin => origin })"),
        "Dot;"
    );
}

#[test]
fn a_const_is_compared_with_a_guard_not_a_pattern() {
    // A lower-case name in a pattern always binds, so that a pattern means the same typed and untyped.
    assert_eq!(
        typed_ok(
            SHAPES,
            "origin; T(a: 4);",
            "#values.map(|t| match t { u if u == origin => 1, _ => 2 })"
        ),
        "1; 2;"
    );
}

#[test]
fn a_name_that_is_neither_bound_nor_a_const_is_an_error() {
    assert!(typed_err(SHAPES, "Dot;", "#values.map(|s| oops)")
        .contains("oops is not bound by any pattern, nor a const of the types"));
}

#[test]
fn an_untyped_query_cannot_name_a_const() {
    assert!(err("Dot;", "#values.map(|s| origin)")
        .contains("origin is not bound by any pattern; if it is a const, supply the types that declare it"));
    assert!(err("Dot;", "#values.map(|s| shapes::origin)").contains("shapes::origin is a const, which needs the types"));
}

// The rest of an array pattern, bound with `name @ ..`, as a slice pattern is in Rust.

#[test]
fn the_rest_of_an_array_is_bound_with_at() {
    assert_eq!(
        ok(
            "[1, 2, 3]; [4];",
            "#values.map(|xs| match xs { [h, t @ ..] => t, [] => [] })"
        ),
        "[2, 3]; [];"
    );
    assert_eq!(
        ok("Users[1, 2, 3];", "#values.filter_match(|Users[rest @ ..]| rest.len())"),
        "3;"
    );
    assert_eq!(ok("[1, 2];", "#values.filter_match(|[a, b, rest @ ..]| rest)"), "[];");
}

#[test]
fn the_rest_of_a_typed_array_has_the_type_of_an_array_of_its_elements() {
    let types = "enum Shape = Circle { r: Float }, Dot;\nenum Many = Many[Shape];";
    assert_eq!(
        typed_ok(
            types,
            "Many[Dot, Circle { r: 2 }];",
            "#values.filter_match(|Many[_, rest @ ..]| rest[0].r > 1.0)"
        ),
        "true;"
    );
    assert!(
        typed_err(types, "Many[Dot];", "#values.filter_match(|Many[rest @ ..]| rest[0].z)")
            .contains("has a field or a parameter z")
    );
}

#[test]
fn an_outer_const_keeps_its_declared_type_through_an_inner_one() {
    let options = crate::CheckOptions {
        allow_refs: true,
        ..crate::CheckOptions::default()
    };
    let types = "enum U = Unit;\nconst n = 5;\nconst f: Float = n;";
    assert_eq!(
        typed_with(types, "Unit;", "#values.map(|u| f / 2)", None, &options).unwrap(),
        "2.5;"
    );
}

#[test]
fn the_parts_of_a_const_are_bound_with_its_type() {
    let types = "enum U = Unit;\nconst xs = [1.5, 5];\nconst r: { a: Float, b: Float } = { a: 1.5, b: 5 };";
    assert_eq!(
        typed_ok(types, "xs;", "#values.filter_match(|[_, rest @ ..]| rest[0] / 2)"),
        "2.5;"
    );
    assert_eq!(typed_ok(types, "r;", "#values.map(|{ b, .. }| b / 2)"), "2.5;");
}

#[test]
fn collected_elements_have_the_join_of_their_types() {
    // An [Int] and a [Float] make a [[Float]], as they would in the types, so the Int is read as a Float and a Float
    // with the text of a whole number is not read as a Nat. With `--type`, the branches would be refused.
    let types = "enum R = R { ints: [Int], floats: [Float], choose: Bool };";
    let input = "R { ints: [+1], floats: [1.5], choose: true };\nR { ints: [+1], floats: [1.5], choose: false };";
    let query = "#values.map(|r| if r.choose then r.ints else r.floats endif).collect().iter()\
                 .flat_map(|a| a.iter()).map(|n| n + 1)";
    assert_eq!(typed(types, input, query, None).unwrap(), "2.0; 2.5;");
    let whole = "R { ints: [+1], floats: [5], choose: true };\nR { ints: [+1], floats: [5], choose: false };";
    let halves = "#values.map(|r| if r.choose then r.ints else r.floats endif).collect().iter()\
                  .flat_map(|a| a.iter()).map(|n| n / 2)";
    assert_eq!(typed(types, whole, halves, None).unwrap(), "0.5; 2.5;");
}

#[test]
fn collected_records_join_their_fields_by_name() {
    // The fields of the two records are declared in different orders, and are paired by name, so the join is
    // { x: Float, y: Float } and the Int is read as a Float. With `--type`, the branches would be refused.
    let types = "enum R = R { p: { x: Int, y: Int }, q: { y: Float, x: Float }, choose: Bool };";
    let input = "R { p: { x: +1, y: +1 }, q: { y: 1.5, x: 5 }, choose: true };\n\
                 R { p: { x: +1, y: +1 }, q: { y: 1.5, x: 5 }, choose: false };";
    let query = "#values.map(|r| if r.choose then r.p else r.q endif).collect().iter().map(|v| v.x / 2)";
    assert_eq!(typed(types, input, query, None).unwrap(), "0.5; 2.5;");
}

#[test]
fn collected_elements_keep_a_type_with_a_part_not_known() {
    // The type of r is { a: Float, t: T }, with T not known, which is the same for every element.
    let types = "enum W<T> = W { r: { a: Float, t: T } };";
    assert_eq!(
        typed_ok(
            types,
            "W { r: { a: 5, t: [] } };",
            "#values.map(|w| w.r).collect().iter().map(|r| r.a / 2)"
        ),
        "2.5;"
    );
}

#[test]
fn an_array_literal_keeps_the_types_of_its_elements() {
    let types = "enum U = Unit;\nconst h: Float = 5;";
    assert_eq!(typed_ok(types, "Unit;", "#values.map(|u| [h][0] / 2)"), "2.5;");
    assert_eq!(typed_ok(types, "Unit;", "#values.map(|u| [1, h][0] / 2)"), "0.5;");
}

#[test]
fn the_new_value_of_an_update_is_checked_with_the_parameter_in_scope() {
    let types = "enum C = C { a: Nat, b: String };";
    // No value reaches the closure, so only the check before the run can find the mistake.
    let e = typed(
        types,
        "C { a: 1, b: \"x\" };",
        "#values.filter(|c| false).map(|c| c.update(|x| x.a = x.b))",
        Some("C"),
    )
    .unwrap_err();
    assert!(e.starts_with("before any value:"), "{}", e);
    assert!(e.contains("does not fit"), "{}", e);
}

#[test]
fn a_number_widens_inside_an_array_that_an_update_assigns() {
    let types = "enum C = C { ns: [Nat], fs: [Float] };";
    assert_eq!(
        typed(
            types,
            "C { ns: [1], fs: [2.5] };",
            "#values.map(|c| c.update(|x| x.fs = c.ns))",
            Some("C")
        )
        .unwrap(),
        "C { ns: [1], fs: [1] };"
    );
}

#[test]
fn a_const_of_another_type_does_not_fit_an_enum_field() {
    let types = "enum Shape = Dot, Circle { r: Nat };\nconst t: Bool = true;\nconst d: Shape = Dot;\n\
                 enum H = H { s: Shape };";
    let e = typed_err(types, "H { s: Dot };", "#values.map(|h| h.update(|x| x.s = t))");
    assert!(e.contains("does not fit"), "{}", e);
    assert_eq!(
        typed_ok(
            types,
            "H { s: Circle { r: 1 } };",
            "#values.map(|h| h.update(|x| x.s = d))"
        ),
        "H { s: Dot };"
    );
}

#[test]
fn the_declared_type_of_a_new_value_decides_whether_it_fits() {
    let types = "enum C = C { a: [Nat], n: Nat, f: Float };\nconst h: Float = 5;\nconst k = 5;";
    let input = "C { a: [1], n: 1, f: 1.5 };";
    for refused in ["x.a = [h]", "x.n = h"] {
        let e = typed_err(types, input, &format!("#values.map(|c| c.update(|x| {}))", refused));
        assert!(e.contains("does not fit"), "{}: {}", refused, e);
    }
    assert_eq!(
        typed_ok(
            types,
            input,
            "#values.map(|c| c.update(|x| x.a = [k]).update(|x| x.n = k).update(|x| x.f = h))"
        ),
        "C { a: [5], n: 5, f: 5 };"
    );
}

#[test]
fn a_const_that_an_input_names_fits_by_its_declared_type() {
    // The input names the consts, so the references reach the fitting of the new value unexpanded.
    let types = "enum Shape = Dot, Circle { r: Nat };\nconst d: Shape = Dot;\nconst w: Float = 5;\n\
                 enum H = H { s: Shape, t: Shape, n: Nat, f: Float };";
    let input = "H { s: Dot, t: d, n: 1, f: w };";
    assert_eq!(
        typed_ok(types, input, "#values.map(|h| h.update(|x| x.s = h.t))"),
        "H { s: d, t: d, n: 1, f: w };"
    );
    let e = typed_err(types, input, "#values.map(|h| h.update(|x| x.n = h.f))");
    assert!(e.contains("does not fit"), "{}", e);
}

// Walking a tree with walk_match.

const TREE: &str = "Branch { left: Leaf { n: 1 }, right: Branch { left: Leaf { n: 2 }, right: Leaf { n: 3 } } };";
const TREE_TYPES: &str = "enum Node = Leaf { n: Nat }, Branch { left: Node, right: Node };";

#[test]
fn walk_match_visits_every_node_before_order_and_all() {
    let walk = "#values.walk_match(|Branch { left, right }| [left, right])";
    assert_eq!(
        ok(
            TREE,
            &format!(
                "{}.map(|n| match n {{ Leaf {{ n }} => n, Branch {{ .. }} => 0 }})",
                walk
            )
        ),
        "0; 1; 0; 2; 3;"
    );
    assert_eq!(ok(TREE, &format!("{}.count()", walk)), "5;");
    assert_eq!(
        ok(TREE, &format!("{}.filter_match(|Leaf {{ n }}| n)", walk)),
        "1; 2; 3;"
    );
}

#[test]
fn a_node_that_does_not_match_has_no_children() {
    assert_eq!(
        ok(
            "Leaf { n: 1 };",
            "#values.walk_match(|Branch { left, right }| [left, right])"
        ),
        "Leaf { n: 1 };"
    );
}

#[test]
fn walk_match_accepts_a_plain_name_and_matches_inside() {
    assert_eq!(
        ok(
            TREE,
            "#values.walk_match(|n| match n { Branch { left, right } => [left, right], _ => [] }).count()"
        ),
        "5;"
    );
}

#[test]
fn a_missing_field_is_not_taken_for_no_children() {
    let e = err(TREE, "#values.walk_match(|n| [n.left, n.right]).count()");
    assert!(
        e.contains("This Leaf does not give left, and without the types"),
        "{}",
        e
    );
}

#[test]
fn each_input_value_is_walked_in_turn() {
    assert_eq!(
        ok(
            "Branch { left: Leaf { n: 1 }, right: Leaf { n: 2 } }; Leaf { n: 3 };",
            "#values.walk_match(|Branch { left, right }| [left, right]).filter_match(|Leaf { n }| n)"
        ),
        "1; 2; 3;"
    );
}

#[test]
fn the_children_of_a_node_are_only_found_when_the_walk_goes_on() {
    // The walk gives the root, its child and the child's child, and only a fourth item runs the closure on `1`.
    let input = "{ next: { next: 1 } };";
    assert_eq!(ok(input, "#values.walk_match(|n| [n.next]).take(3).count()"), "3;");
    let e = err(input, "#values.walk_match(|n| [n.next]).take(4).count()");
    assert!(e.contains("has no fields"), "{}", e);
}

#[test]
fn a_walk_that_never_ends_is_stopped_by_the_factor() {
    // The value has 3 nodes, so the walk may visit 6 of them.
    let e = err("{ a: 1, b: 2 };", "#values.walk_match(|n| [n]).count()");
    assert!(
        e.contains("more than 6 values") && e.contains("2 times the 3 nodes") && e.contains("--walk-factor"),
        "{}",
        e
    );
    // Duplicating a child doubles every level, which is stopped as well.
    let e = err(TREE, "#values.walk_match(|n| [n, n]).count()");
    assert!(e.contains("more than"), "{}", e);
}

#[test]
fn the_factor_one_allows_only_walks_that_pick_out_parts() {
    let walk = "#values.walk_match(|Branch { left, right }| [left, right]).count()";
    assert_eq!(with_walk_factor(1, || ok(TREE, walk)), "5;");
    // The tree has 8 nodes, and 8 copies of its left leaf, of 2 nodes each, are 16 nodes waiting to be visited.
    let copies = ["left"; 8].join(", ");
    let e = with_walk_factor(1, || {
        err(
            TREE,
            &format!("#values.walk_match(|Branch {{ left, .. }}| [{}]).count()", copies),
        )
    });
    assert!(
        e.contains("more than 8 nodes waiting to be visited") && e.contains("1 times the 8 nodes"),
        "{}",
        e
    );
}

#[test]
fn a_walk_that_makes_data_needs_a_larger_factor() {
    // From the one node `0` the walk makes 11 values, so it needs the factor 11.
    let count = "#values.walk_match(|n| if n < 10 then [n + 1] else [] endif).count()";
    assert_eq!(with_walk_factor(11, || ok("0;", count)), "11;");
    let e = with_walk_factor(10, || err("0;", count));
    assert!(e.contains("more than 10 values"), "{}", e);
}

#[test]
fn the_closure_of_walk_match_must_give_an_array() {
    let e = err(TREE, "#values.walk_match(|n| 1)");
    assert!(
        e.starts_with("before any value") && e.contains("must give the array of the children"),
        "{}",
        e
    );
    let e = err(TREE, "#values.walk_match(|a, b| [a])");
    assert!(
        e.starts_with("before any value") && e.contains("takes one parameter"),
        "{}",
        e
    );
}

#[test]
fn walk_match_is_checked_against_the_types() {
    let walk = "#values.walk_match(|Branch { left, right }| [left, right]).filter_match(|Leaf { n }| n)";
    assert_eq!(typed(TREE_TYPES, TREE, walk, Some("Node")).unwrap(), "1; 2; 3;");
    let e = typed(TREE_TYPES, TREE, "#values.walk_match(|Leaf { n }| [n])", Some("Node")).unwrap_err();
    assert!(
        e.starts_with("before any value") && e.contains("gives a child that is Nat"),
        "{}",
        e
    );
    // A literal that has no type of its own is still refused where a Node is expected.
    let e = typed(TREE_TYPES, TREE, "#values.walk_match(|n| [0]).take(2)", Some("Node")).unwrap_err();
    assert!(
        e.starts_with("before any value") && e.contains("gives a child that is a Nat"),
        "{}",
        e
    );
    // A child that cannot be evaluated is an error of the query, not a child that is taken to fit.
    let e = typed(
        TREE_TYPES,
        TREE,
        "#values.walk_match(|n| [n.missing]).take(1)",
        Some("Node"),
    )
    .unwrap_err();
    assert!(e.starts_with("before any value") && e.contains("missing"), "{}", e);
    // Each branch of an `if` or a `match` is checked, and so is an iterator that the closure gives.
    let e = typed(
        TREE_TYPES,
        TREE,
        "#values.walk_match(|Leaf { n }| if true then [n] else [] endif)",
        Some("Node"),
    );
    assert!(e.unwrap_err().contains("gives a child that is Nat"));
    let walk = "#values.walk_match(|Leaf { n }| match n { 0 => [], k => [k] })";
    assert!(typed(TREE_TYPES, TREE, walk, Some("Node"))
        .unwrap_err()
        .contains("gives a child that is Nat"));
    let walk = "#values.walk_match(|Branch { left, right }| if true then [left] else [right] endif).count()";
    assert_eq!(typed(TREE_TYPES, TREE, walk, Some("Node")).unwrap(), "2;");
    let words = "enum Word = Text { text: String };";
    let e = typed(
        words,
        "Text { text: \"ab\" };",
        "#values.walk_match(|Text { text }| text.char_strings())",
        Some("Word"),
    );
    assert!(e.unwrap_err().contains("gives a child that is String"));
    // A constructor of a generic type fits, though its type arguments are not written.
    let list = "enum List<T> = Nil, Cons(T, List<T>);";
    let values = "Cons(1, Cons(2, Nil));";
    let walk = "#values.walk_match(|Cons(_, rest)| [rest]).count()";
    assert_eq!(typed(list, values, walk, Some("List<Nat>")).unwrap(), "3;");
    let walk = "#values.walk_match(|Cons(_, rest)| [Nil]).count()";
    assert_eq!(typed(list, values, walk, Some("List<Nat>")).unwrap(), "2;");
    // A pattern of the wrong constructor is refused as it is in `filter_match`.
    let e = typed(TREE_TYPES, TREE, "#values.walk_match(|Twig { x }| [x])", Some("Node")).unwrap_err();
    assert!(e.starts_with("before any value"), "{}", e);
}

#[test]
fn an_argument_that_is_left_out_counts_as_a_node_of_the_walk() {
    // `Branch()` has one written node, but the closure finds two default leaves in it, so they are in the budget.
    let types = "enum Node = Leaf, Branch(left?: Node, right?: Node);";
    let walk = "#values.walk_match(|Branch(left, right)| [left, right]).count()";
    assert_eq!(typed(types, "Branch();", walk, Some("Node")).unwrap(), "3;");
    assert_eq!(typed(types, "Branch(left: Leaf);", walk, Some("Node")).unwrap(), "3;");
    // Written out, the same value is counted as it always was.
    assert_eq!(typed(types, "Branch(Leaf, Leaf);", walk, Some("Node")).unwrap(), "3;");
}

#[test]
fn a_default_inside_a_member_is_counted_in_whatever_order_the_members_are_written() {
    // The message gives the count of the value that the walk started from, which is 4 only if the default that `Val()`
    // leaves out is counted.
    let types = "enum Node<T> = Leaf, Val(v?: [T]), Two(a: Node<T>, b: T), Rec { x: Node<T>, y: Node<T> };";
    let walk = "#values.walk_match(|n| [n, n]).count()";
    for input in ["Rec { y: Val(), x: Leaf };", "Two(b: 5, a: Val());"] {
        let e = with_walk_factor(1, || typed(types, input, walk, Some("Node<Nat>"))).unwrap_err();
        assert!(e.contains("1 times the 4 nodes"), "{}: {}", input, e);
    }
}

#[test]
fn nested_walks_are_checked_without_doubling_the_work_at_each_level() {
    // A child of a walk is checked and then fitted to the type of the node, and each child here holds a walk of its
    // own. When fitting checked the parts of a child again, the work doubled at each of the 25 levels, so this took
    // about a minute; the regression would show as a test that is slow rather than one that fails. The query is near
    // the parser's limit on depth, so it needs the stack that the command has.
    crate::test_support::on_a_main_sized_stack(|| {
        let types = "enum Node = Leaf { n: Nat }, Branch { children: [Node] };";
        let mut child = String::from("n");
        for _ in 0..25 {
            child = format!("Leaf {{ n: n.children.iter().walk_match(|n| [{}]).count() }}", child);
        }
        let query = format!("#values.walk_match(|n| [{}]).take(1)", child);
        assert_eq!(
            typed(types, "Leaf { n: 1 };", &query, Some("Node")).unwrap(),
            "Leaf { n: 1 };"
        );
    });
}

#[test]
fn a_const_counts_as_its_value_in_the_walk() {
    // The query sees into a const, so `tree` is the five nodes of its value, not the one of its name, and the walk of
    // the const is the walk of the value written out, at the factor 1 as at any other.
    let types = "enum Node = Leaf { n: Nat }, Branch { left: Node, right: Node };\n\
                 const tree: Node = Branch { left: Leaf { n: 1 }, right: Leaf { n: 2 } };";
    let walk = "#values.walk_match(|Branch { left, right }| [left, right]).count()";
    for input in ["tree;", "Branch { left: Leaf { n: 1 }, right: Leaf { n: 2 } };"] {
        assert_eq!(typed(types, input, walk, Some("Node")).unwrap(), "3;");
        assert_eq!(
            with_walk_factor(1, || typed(types, input, walk, Some("Node"))).unwrap(),
            "3;"
        );
    }
    // A const inside a value is counted in the same way.
    let input = "Branch { left: tree, right: Leaf { n: 3 } };";
    assert_eq!(
        with_walk_factor(1, || typed(types, input, walk, Some("Node"))).unwrap(),
        "5;"
    );
}

#[test]
fn a_chain_of_consts_too_large_to_count_does_not_overflow_the_walk() {
    // Each const uses the one before it twice, so `c70` stands for a tree of about 2^71 nodes. Each const is counted
    // once, so the count is quick, and it saturates rather than overflowing.
    let options = crate::CheckOptions {
        allow_refs: true,
        ..crate::CheckOptions::default()
    };
    let mut types = String::from("enum Node = Leaf { n: Nat }, Branch { left: Node, right: Node };\n");
    types.push_str("const c0: Node = Leaf { n: 1 };\n");
    for i in 1..=70 {
        types.push_str(&format!(
            "const c{}: Node = Branch {{ left: c{}, right: c{} }};\n",
            i,
            i - 1,
            i - 1
        ));
    }
    let walk = "#values.walk_match(|Branch { left, right }| [left, right]).take(3).count()";
    assert_eq!(typed_with(&types, "c70;", walk, Some("Node"), &options).unwrap(), "3;");
    let walk = "#values.walk_match(|Branch { left, right }| [left, right]).count()";
    assert_eq!(typed_with(&types, "c5;", walk, Some("Node"), &options).unwrap(), "63;");
}

#[test]
fn a_value_that_the_walk_builds_may_not_outgrow_the_limit() {
    // Each step doubles the value, and one child is visited at a time, so the visits alone would not stop it. The array
    // has 17 nodes, so the walk may hold 34, and the first child, a record of two copies of it, has 35.
    let zeroes = "[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];";
    let e = err(zeroes, "#values.walk_match(|n| [{ a: n, b: n }]).count()");
    assert!(
        e.contains("This walk holds more than 34 nodes waiting to be visited")
            && e.contains("2 times the 17 nodes")
            && e.contains("--walk-factor"),
        "{}",
        e
    );
    // A bigger factor lets the first child through, and the second, which has 71 nodes, is too much for 68.
    let e = with_walk_factor(4, || err(zeroes, "#values.walk_match(|n| [{ a: n, b: n }]).count()"));
    assert!(e.contains("more than 68 nodes"), "{}", e);
    // A closure that only picks out parts is never near it, and a walk that visits too many values still says so.
    assert_eq!(
        with_walk_factor(1, || ok(
            TREE,
            "#values.walk_match(|Branch { left, right }| [left, right]).count()"
        )),
        "5;"
    );
    let e = err("{ a: 1, b: 2 };", "#values.walk_match(|n| [n]).count()");
    assert!(e.contains("This walk visited more than 6 values"), "{}", e);
}

#[test]
fn the_copies_that_a_walk_leaves_waiting_count_against_the_limit() {
    // `[n, n]` makes no child larger than its input, but each level leaves a full copy waiting, so the memory of the
    // walk grew with the square of the input until the visits ran out. The array has 17 nodes, so the walk may hold
    // 34: the first two copies are exactly that, and the next two, under the first copy, are too many.
    let zeroes = "[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];";
    let e = err(zeroes, "#values.walk_match(|n| [n, n]).count()");
    assert!(
        e.contains("This walk holds more than 34 nodes waiting to be visited"),
        "{}",
        e
    );
    // What waits for a walk of distinct parts is separate parts of the input, so even the factor 1 is enough.
    let walk = "#values.walk_match(|Branch { left, right }| [left, right]).count()";
    assert_eq!(with_walk_factor(1, || ok(TREE, walk)), "5;");
}

#[test]
fn the_children_of_a_node_are_made_together_before_the_first_is_yielded() {
    // A lazy stream of children would keep the closure's environment, and an owned copy of `n`, alive at every level,
    // which the limit on waiting nodes could not count. So the children of a node are made together, and an error in
    // the second stops `take(2)` before it receives the first, where `flat_map` stops before the error.
    let query = "#values.walk_match(|n| [{ x: 1 }, {}].iter().map(|c| c.x)).take(2).count()";
    let e = err("0;", query);
    assert!(e.contains("This record has no field x"), "{}", e);
    let flat = "#values.flat_map(|n| [{ x: 1 }, {}].iter().map(|c| c.x)).take(1).count()";
    assert_eq!(ok("0;", flat), "1;");
}

/// An error at a part of a value that the query built from its inputs, such as a child that a walk's closure gives,
/// names the file that the part came from, and not the query.
#[test]
fn an_error_at_a_part_of_a_built_value_names_the_file_of_the_part() {
    let input = "{ next: { next: {} } };";
    for query in [
        "#values.walk_match(|n| [n.next]).count()",
        "#values.map(|v| [v.next.next][0].next)",
        "#values.map(|v| { a: v.next.next }.a.next)",
        "#values.map(|v| P(v.next.next).0.next)",
        "#values.map(|v| [v.next.next]).flat_map(|a| a).map(|n| n.next)",
        "#values.map(|v| match [v, v.next.next] { [_, rest @ ..] => rest[0].next, _ => 0 })",
    ] {
        let e = err(input, query);
        assert!(
            e.starts_with("ERROR: This record has no field next (in.values, line 1, col 17)"),
            "{}: {}",
            query,
            e
        );
    }
    // A part that the query itself made is still reported in the query.
    let e = err(input, "#values.map(|v| [{}][0].next)");
    assert!(
        e.starts_with("ERROR: This record has no field next (<query>, line 1, col 18)"),
        "{}",
        e
    );
}

#[test]
fn values_collected_from_two_files_keep_their_files() {
    let files = [("a.values", "{ x: 1 };"), ("b.values", "\n\n{ y: 2 };")];
    let e = query_files(&files, "#values.collect().iter().map(|v| v.x)").unwrap_err();
    assert!(
        e.starts_with("ERROR: This record has no field x (b.values, line 3, col 1)"),
        "{}",
        e
    );
    let e = query_files(&files, "#values.collect().last().unwrap_or({}).x").unwrap_err();
    assert!(
        e.starts_with("ERROR: This record has no field x (b.values, line 3, col 1)"),
        "{}",
        e
    );
}

#[test]
fn update_gives_the_new_part_its_own_file_and_keeps_the_others() {
    let files = [("a.values", "{ x: 1 };"), ("b.values", "\n\n{ y: 2 };")];
    let changed = "{ p: #values.collect() }.update(|r| r.p[0] = { z: 3 })";
    let e = query_files(&files, &format!("{}.p[1].x", changed)).unwrap_err();
    assert!(
        e.starts_with("ERROR: This record has no field x (b.values, line 3, col 1)"),
        "{}",
        e
    );
    let e = query_files(&files, &format!("{}.p[0].x", changed)).unwrap_err();
    assert!(
        e.starts_with("ERROR: This record has no field x (<query>, line 1, col 46)"),
        "{}",
        e
    );
}

#[test]
fn a_regex_is_compared_by_its_pattern_and_has_no_order() {
    assert_eq!(ok("", r#"Regex@"a" == Regex@r"a""#), "true;");
    assert_eq!(ok("", r#"Regex@"a" in [Regex@"b", Regex@"a"]"#), "true;");
    assert_eq!(ok("", r#"Regex@r"\p{L}""#), "Regex@r\"\\p{L}\";");
    assert!(err("", r#"Regex@"a" == "a""#).contains("a Regex"));
    assert!(err("", r#"Regex@"a" < Regex@"b""#).contains("this is a Regex"));
    assert!(err("", r#"Regex@"(""#).contains("Invalid Regex"));
}

#[test]
fn a_regex_may_be_written_between_slashed_quotes() {
    assert_eq!(ok("", r#"⫽a//b⫽ == Regex@"a//b""#), "true;");
    assert_eq!(ok("", "⫽a⫽ // A comment."), "Regex@r\"a\";");
    assert!(err("", "⫽a").contains("Unterminated Regex"));
    assert!(err("", r"1 == ⫽ab\d⫽").contains("col 9"));
}

#[test]
fn each_word_after_the_match_operator_says_how_much_has_to_match() {
    // Which of the words, in the order full, substring, prefix and suffix, find "ab" in each string.
    for (text, found) in [
        ("ab", [true, true, true, true]),
        ("abx", [false, true, true, false]),
        ("xab", [false, true, false, true]),
        ("xabx", [false, true, false, false]),
    ] {
        for ((word, _), expected) in ADVERBS.iter().zip(found) {
            let query = format!(r#""{text}" =~ {word} ⫽ab⫽"#);
            assert_eq!(ok("", &query), format!("{expected};"), "{query}");
        }
    }
}

#[test]
fn the_right_side_of_a_match_is_any_regex() {
    let types = "enum E = E(text: String, full: Regex); const digits = ⫽[0-9]+⫽;";
    let input = r#"E("12", ⫽1.⫽);"#;
    let run = |query: &str| typed(types, input, query, Some("E"));
    // A const, and a field with the name of one of the words, which is not reserved.
    assert_eq!(run("#values.map(|e| e.text =~ full digits)").unwrap(), "true;");
    assert_eq!(
        run("#values.map(|e| match e with E(t, full) => t =~ full full endmatch)").unwrap(),
        "true;"
    );
    assert_eq!(run("#values.map(|e| e.text =~ full e.full)").unwrap(), "true;");
    assert_eq!(ok("", r#"matches!("a" =~ full ⫽a⫽, true)"#), "true;");
}

#[test]
fn a_match_without_one_of_the_words_or_between_the_wrong_types_is_an_error() {
    let needs_word = "=~ needs full, substring, prefix or suffix after it";
    for query in [r#""a" =~ ⫽a⫽"#, r#""a" =~ whole ⫽a⫽"#, r#""a" =~"#] {
        assert!(err("", query).contains(needs_word), "{query}");
    }
    assert!(err("", r#""a" =~ full "a""#).contains("=~ needs a Regex on its right, and was given a String"));
    assert!(err("", "1 =~ full ⫽a⫽").contains("=~ needs a String on its left, and was given a Nat"));
    assert!(err("", r#""a" =~ full ⫽a⫽ == true"#).contains("cannot be chained"));
    // The data decides these.
    assert!(err("1;", "#values.map(|n| n =~ full ⫽a⫽)").contains("on its left"));
    assert!(err("1;", r#"#values.map(|n| "a" =~ full n)"#).contains("on its right"));
}

#[test]
fn the_types_of_a_match_are_checked_before_any_value() {
    let types = "enum E = E(text: String, n: Nat, maybe: String?);";
    for (query, expected) in [
        ("#values.map(|e| e.n =~ full ⫽a⫽)", "on its left, and was given a Nat"),
        (
            "#values.map(|e| e.maybe =~ full ⫽a⫽)",
            "on its left, and was given an Option",
        ),
        (
            "#values.map(|e| e.text =~ full e.text)",
            "on its right, and was given a String",
        ),
    ] {
        let error = typed(types, "", query, Some("E")).expect_err(query);
        assert!(error.contains(expected), "{query}: {error}");
    }
}

#[test]
fn a_typed_query_refuses_operands_that_the_types_show_do_not_fit() {
    let types = "enum Colour = Red, Green;\n\
                 enum E = E { n: Nat, i: Int, f: Float, s: String, b: Bool, c: Colour, list: [Nat], o: Nat? };";
    let checked = |body: &str| {
        let query = format!("#values.map(|e| {body})");
        typed(types, "", &query, Some("E"))
    };
    for (body, expected) in [
        ("e.s < e.n", "no common type"),
        ("e.n + e.s", "no common type"),
        ("e.n < e.f", "no common type"),
        ("e.n + 1.5", "no common type"),
        ("e.n - e.i", "no common type"),
        ("e.s - e.s", "- needs numbers"),
        ("e.b + 1", "+ needs numbers"),
        ("e.b < e.b", "< compares numbers"),
        ("e.s == e.n", "no common type"),
        ("e.c == e.o", "no common type"),
        ("e.s && true", "&& needs a Bool"),
        ("e.n or e.b", "|| needs a Bool"),
        ("!e.n", "! needs a Bool"),
        ("-e.s", "- needs a number"),
        ("e.s as Int", "as needs a number"),
        ("if e.n then 1 else 2 endif", "A condition needs a Bool"),
        ("match e.n with x if x => 1, _ => 2 endmatch", "A guard needs a Bool"),
        ("match e.n with \"a\" => 1, _ => 2 endmatch", "never matches"),
        ("e.s[0]", "An index needs an array"),
        ("e.list[e.i]", "An index needs a Nat"),
        ("e.n.len()", "has no method len"),
        ("e.c.len()", "has no method len"),
        ("e.list.is_some()", "has no method is_some"),
        ("e.s.starts_with(e.n)", "starts_with needs a String"),
        ("e.list.get(e.s)", "get needs a Nat"),
        ("e.s in e.list", "no common type"),
        ("e.s in [1, 2]", "no common type"),
        ("e.s in 1..3", "no common type"),
        ("e.list.contains(e.s)", "no common type"),
        ("e.list.iter().filter(|x| x).count()", "filter needs a Bool"),
        ("e.list.iter().any(|x| x + 1)", "any needs a Bool"),
    ] {
        let error = checked(body).expect_err(body);
        assert!(error.starts_with("before any value"), "{body}: {error}");
        assert!(error.contains(expected), "{body}: {error}");
    }
    for body in [
        "e.n + 1 > e.n",
        "e.i + 1 < 2",
        "e.f * 2 > 1.5",
        "e.n as Float < e.f",
        "-e.n < e.i",
        "e.s + \"x\" == e.s",
        "e.b and not(e.s =~ full ⫽a⫽) or e.n == 0",
        "e.c == Red",
        "e.o == None",
        "e.n in e.list and e.n in 1..=3",
        "e.list.iter().all(|x| x < e.n)",
        "match e.o { Some(x) => x > 0, None => false }",
    ] {
        checked(body).unwrap_or_else(|error| panic!("{body}: {error}"));
    }
}

#[test]
fn a_whole_number_adapts_to_data_of_any_kind_in_arithmetic() {
    let input = "{ price: 2.0 };";
    for query in [
        "#values.map(|v| v.price * 2 > 1.5)",
        "#values.map(|v| 1 + v.price > 2.5)",
    ] {
        assert_eq!(ok(input, query), "true;", "{query}");
    }
    assert!(err("{ price: 2 };", "#values.map(|v| v.price * 2 > 1.5)").contains("Nat"));
}

#[test]
fn nested_membership_is_checked_without_doubling_the_work_at_each_level() {
    // The parser is allowed the stack of a main thread, which a test thread is smaller than in a debug build.
    crate::test_support::on_a_main_sized_stack(|| {
        let mut set = "1".to_string();
        for _ in 0..40 {
            set = format!("(if {set} in [1] then 1 else 2 endif)");
        }
        let query = format!("#values.map(|n| n in [{set}])");
        assert_eq!(typed("enum E = E;", "", &query, Some("Nat")).unwrap(), "");
    });
}

#[test]
fn a_where_is_kept_with_its_position_and_ends_where_its_expression_does() {
    let types = "enum R =\n    Span(lo: Nat, hi: Nat) where lo < hi\n        and hi in [1, 2], // two, or; more\n    \
                 Pick(x: Nat) where match x with 0 => false, _ => true endmatch,\n    \
                 Code { where: String } where where == r\";\",\n    Plain;";
    let parsed = crate::parser::parse_file(types, crate::parser::Experimental::default()).1;
    let Ok(crate::parser::Parsed::Types(file)) = parsed else {
        panic!("the types parse")
    };
    let clauses: Vec<_> = file.enums[0]
        .variants
        .iter()
        .map(|v| {
            v.where_clause
                .as_ref()
                .map(|w| (w.text.as_str(), w.pos.line, w.pos.col))
        })
        .collect();
    assert_eq!(
        clauses,
        vec![
            Some(("lo < hi\n        and hi in [1, 2]", 2, 34)),
            Some(("match x with 0 => false, _ => true endmatch", 4, 24)),
            Some(("where == r\";\"", 5, 34)),
            None,
        ]
    );
}

#[test]
fn a_name_in_a_where_is_resolved_as_the_file_writes_it() {
    let source = crate::Source {
        name: "a.types".to_string(),
        text: "enum A = P(x: Nat) where x < other::y;".to_string(),
    };
    let found = crate::check_sources(&[source]).diagnostics;
    assert!(found[0].message.contains("Unknown group other"), "{}", found[0].message);
    assert_eq!((found[0].pos.line, found[0].pos.col), (1, 30));
}

/// The messages of checking a types file.
fn types_errors(types: &str) -> Vec<String> {
    let source = crate::Source {
        name: "a.types".to_string(),
        text: types.to_string(),
    };
    let report = crate::check_sources(&[source]);
    report.diagnostics.into_iter().map(|d| d.message).collect()
}

#[test]
fn a_where_that_fits_the_types_is_accepted() {
    let types = "const top: Nat = 10;\n\
                 enum Shape =\n\
                     Span(lo: Nat, hi: Nat) where lo < hi and self.0 < top and self.hi == hi,\n\
                     Code { hex: String } where hex =~ full ⫽[0-9a-f]+⫽ and self.hex.char_count() > 0,\n\
                     Tags[String] where self.iter().all(|t| t != \";\") and self[0] == \"a\" and \"a\" in self,\n\
                     Named(Float, unit: String) where self.0 > 0.5 and unit in [\"m\", \"s\"],\n\
                     Pair(a: Nat, b: Nat) where self != Pair(0, 0) and match a with 0 => true, _ => b > 0 endmatch;\n\
                 enum Box<T> = Box(a: T, b: T) where a == b or a in [b], Many { xs: [T] } where xs.len() > 0;";
    assert_eq!(types_errors(types), Vec::<String>::new());
}

#[test]
fn a_where_that_does_not_fit_the_types_is_refused_when_the_file_is_read() {
    for (types, expected) in [
        (
            "enum A = P(x: Nat) where x + 1;",
            "A where must be a Bool, and this is a Nat",
        ),
        ("enum A = P(x: Nat) where self.iter();", "no method iter"),
        ("enum A = P(x: Nat) where y > 0;", "y is not bound"),
        ("enum A = P(x: Nat) where x < \"a\";", "no common type"),
        ("enum A = P(x: Nat) where #values.count() > x;", "it has no #values"),
        ("enum A = P(x: Nat) where x == Q;", "Unknown constructor Q"),
        (
            "enum A = P(x: Nat) where self.y > 0, Q(y: Nat);",
            "P has no field or parameter y",
        ),
        (
            "enum A = P(x: Nat) where self.1 > 0, Q(Nat, Nat);",
            "P has no argument 1",
        ),
        (
            "enum A = P[Nat] where self.iter().all(|t| t == \"s\"), Q;",
            "no common type",
        ),
        (
            "enum A<T> = P(a: T, b: T) where a < b;",
            "a value of the type parameter T",
        ),
        (
            "enum A<T> = P(x: T) where x.0 > 0;",
            "A value of the type parameter T has no argument 0",
        ),
        (
            "enum A<T> = P(x: T) where match x with [a] => true, _ => false endmatch;",
            "An array never matches a value of the type parameter T",
        ),
        (
            "enum A<T> = P(x: T) where match x with { a: n } => true, _ => false endmatch;",
            "A record never matches a value of the type parameter T",
        ),
        (
            "enum A<T> = P(x: T) where match x with true => true, _ => false endmatch;",
            "true never matches a value of the type parameter T",
        ),
        (
            "enum C = D; enum A<T> = P(x: T) where match x with D => true, _ => false endmatch;",
            "D never matches a value of the type parameter T",
        ),
        ("enum M = A[Nat], B(x: Nat) where self.len() > 0;", "has no method len"),
        (
            "enum M = A[Nat], B(x: Nat) where x in self;",
            "needs an array or a range on its right",
        ),
        (
            "enum M = A[Nat], B(x: Nat) where self[0] == x;",
            "An index needs an array before it",
        ),
    ] {
        let found = types_errors(types);
        assert!(
            found.len() == 1 && found[0].contains(expected),
            "{}: {:?}",
            types,
            found
        );
    }
}

/// The message of checking one value against a types file, with its note, or an empty string.
fn validation(types: &str, value: &str) -> String {
    let source = |name: &str, text: &str| crate::Source {
        name: name.to_string(),
        text: text.to_string(),
    };
    let options = crate::CheckOptions {
        allow_refs: true,
        ..Default::default()
    };
    let report = crate::check_sources_with(&[source("a.types", types), source("a.values", value)], &options);
    report
        .diagnostics
        .iter()
        .map(|d| {
            format!(
                "{}:{} {}; {}",
                d.pos.line,
                d.pos.col,
                d.message,
                d.note.as_deref().unwrap_or("")
            )
        })
        .collect()
}

#[test]
fn a_value_that_breaks_its_where_is_refused_with_the_first_false_conjunct() {
    let types = "enum Span = Span(lo?: Nat, hi?: Nat)\n    where lo < hi and // the order\n          hi < 100;\n\
                 enum Name = Name { it: String } where it != \"\" && it.char_count() < 3;\n\
                 enum Tags = Tags[String] where self.len() > 0;\n\
                 enum W = W(Span, Span) where self.0.hi < self.1.lo or self.1.hi < self.0.lo;\n\
                 enum P = P(n: Nat, d: Nat) where d > 0 and n / d < 10;\n\
                 enum B<T> = B(a: T, b: T) where a == b;";
    for value in [
        "Span(1, 2);",
        "Span(hi: 5);",
        "Name { it: \"ab\" };",
        "Tags[\"a\"];",
        "P(1, 1);",
        "B(1, 1);",
    ] {
        assert_eq!(validation(types, value), "", "{}", value);
    }
    for (value, expected) in [
        (
            "Span(3, 2);",
            "1:1 Span fails its where clause: lo < hi, with lo = 3, hi = 2; the where is at a.types, line 2, col 11",
        ),
        (
            "Span(1, 200);",
            "hi < 100, with hi = 200; the where is at a.types, line 3, col 11",
        ),
        ("Name { it: \"abc\" };", "it.char_count() < 3, with it.char_count() = 3"),
        ("Tags[];", "self.len() > 0, with self.len() = 0"),
        ("P(1, 0);", "d > 0, with d = 0"),
        ("B(\"a\", \"b\");", "a == b, with a = \"a\", b = \"b\""),
        // The values inside are validated first, and a clause that fails there is the one that is reported.
        ("W(Span(5, 1), Span(2, 3));", "1:3 Span fails its where clause: lo < hi"),
        (
            "W(Span(1, 5), Span(2, 3));",
            "1:1 W fails its where clause: self.0.hi < self.1.lo or",
        ),
        ("[Span(1, 2), Span(2, 1)];", "1:14 Span fails"),
    ] {
        let found = validation(types, value);
        assert!(found.contains(expected), "{}: {}", value, found);
    }
}

#[test]
fn a_const_is_validated_where_it_is_declared_whether_it_is_used_or_not() {
    let span = "enum Span = Span(lo: Nat, hi: Nat) where lo < hi;\nenum W = W(Span);\n";
    let found = validation(&format!("{}const bad: Span = Span(9, 1);", span), "1;");
    assert!(
        found.starts_with("3:19 Span fails") && found.contains("in the const bad"),
        "{}",
        found
    );
    // A const that uses one that failed is not reported as well.
    let found = validation(&format!("{}const w = W(bad);\nconst bad = Span(9, 1);", span), "w;");
    assert_eq!(found.matches("fails its where clause").count(), 1, "{}", found);
}

#[test]
fn a_const_that_a_where_relies_on_is_validated_first() {
    let types = "enum P = P(n: Nat) where n < top.n;\nenum Top = Top(n: Nat) where n > 0;\n\
                 const one = P(1);\nconst top = Top(5);";
    assert_eq!(validation(types, "one;"), "");
    let found = validation(&types.replace("Top(5)", "Top(0)"), "one;");
    assert!(found.contains("Top fails") && !found.contains("P fails"), "{}", found);
}

#[test]
fn a_const_that_needs_itself_to_be_validated_is_a_cycle() {
    for types in [
        "enum P = P(n: Nat) where self != origin;\nconst origin = P(0);",
        "enum P = P(n: Nat) where self != b;\nenum Q = Q(P);\nconst a = P(1);\nconst b = a;",
    ] {
        let found = validation(types, "1;");
        assert!(
            found.contains("needs its own value, through the where of P"),
            "{}",
            found
        );
    }
    // A chain that is longer than the call stack is deep is followed all the same.
    let mut types = "enum P = Z, S(p: P) where p != Z or true;\n".to_string();
    for n in (1..3000).rev() {
        types.push_str(&format!("const c{} = S(c{});\n", n, n - 1));
    }
    types.push_str("const c0 = Z;");
    let source = crate::Source {
        name: "a.types".to_string(),
        text: types,
    };
    let options = crate::CheckOptions {
        allow_refs: true,
        ..Default::default()
    };
    let report = crate::check_sources_with(&[source], &options);
    assert!(report.diagnostics.is_empty(), "{}", report.diagnostics[0].message);
}

#[test]
fn a_default_that_breaks_its_where_is_an_error_where_it_is_declared() {
    let span = "enum Span = Span(lo: Nat, hi: Nat) where lo < hi;\n";
    let why = "cannot be optional, as the default of Span fails its where clause: lo < hi, with lo = 0, hi = 0; the \
               where is at a.types, line 1, col 42";
    for (decl, part) in [
        ("enum W = W(at?: Span);", "2:12 Argument at"),
        ("enum W = W { at?: Span };", "2:14 Field at"),
        // The clause is that of a part of the default.
        ("enum W = W(n: Nat, at?: { n: Nat, s: Span });", "2:20 Argument at"),
    ] {
        let types = format!("{}{}", span, decl);
        // It is an error whether or not a value leaves the part out.
        for value in ["1;", "W();"] {
            assert_eq!(validation(&types, value), format!("{} {}", part, why), "{}", decl);
        }
    }
    // A type that is never defaulted is not affected, though its default does not pass.
    for decl in ["enum W = W(at: Span);", "enum W = W(at: Span, all?: [Span]);"] {
        assert_eq!(
            validation(&format!("{}{}", span, decl), "W(Span(1, 2));"),
            "",
            "{}",
            decl
        );
    }
    // A clause may use a const.
    let types = "const least = 1;\nenum N = N(n: Nat) where n >= least;\nenum W = W(n?: N);";
    let found = validation(types, "1;");
    assert!(
        found.starts_with("3:12 Argument n cannot be optional, as the default of N fails its where clause: n >= least"),
        "{}",
        found
    );
}

/// A tree of enums, `L0` to `L13`, on one line. The default of the last has 32,767 nodes, which is over the limit.
fn large_types() -> String {
    let mut types = String::from("enum L0 = L0(Nat, Nat);");
    for n in 1..=13 {
        types.push_str(&format!(" enum L{n} = L{n}(L{p}, L{p});", n = n, p = n - 1));
    }
    types
}

/// The errors of types with a limit on the nodes of a default, without their positions.
fn declaration_errors(types: &str, default_limit: usize) -> Vec<String> {
    let source = crate::Source {
        name: "a.types".to_string(),
        text: types.to_string(),
    };
    let options = crate::CheckOptions {
        default_limit,
        ..Default::default()
    };
    let report = crate::check_sources_with(&[source], &options);
    report.diagnostics.into_iter().map(|d| d.message).collect()
}

#[test]
fn a_default_whose_where_cannot_be_tried_is_not_taken_to_pass() {
    let limit = crate::DEFAULT_VALUE_LIMIT;
    let types = |clause: &str| {
        format!(
            "{} enum Big = Big(l: L13, n: Nat) where {}; enum H = H {{ x?: Big }};",
            large_types(),
            clause
        )
    };
    let unknown = "Cannot tell whether field x can be optional, as the default of Big has more than 10000 nodes, so \
                   its where clause was not tried; raise --default-limit";
    // The limit decides whether there is an answer, and never what it is.
    assert_eq!(declaration_errors(&types("n == 0"), limit), [unknown]);
    assert_eq!(declaration_errors(&types("n > 0"), limit), [unknown]);
    assert!(declaration_errors(&types("n == 0"), 100_000).is_empty());
    let failed = declaration_errors(&types("n > 0"), 100_000);
    assert!(failed[0].starts_with("Field x cannot be optional"), "{:?}", failed);
    // With the prelude, an `Option` is suggested too.
    let user = crate::Source {
        name: "a.types".to_string(),
        text: types("n == 0"),
    };
    let found = crate::check_sources_with(&[crate::prelude_source(), user], &Default::default()).diagnostics;
    assert_eq!(found[0].message, format!("{} or use Option<Big>", unknown));
    // The depth has no setting, so there is none to raise.
    let mut chain = String::from("enum C0 = C0(n: Nat);");
    for n in 1..250 {
        chain.push_str(&format!(" enum C{} = C{}(C{});", n, n, n - 1));
    }
    let deep = format!(
        "{} enum Top = Top(n: Nat, c: C249) where n == 0; enum H = H(x?: Top);",
        chain
    );
    assert_eq!(
        declaration_errors(&deep, limit),
        ["Cannot tell whether argument x can be optional, as the default of Top is nested more than 200 levels deep, \
          so its where clause was not tried"]
    );
}

#[test]
fn a_default_may_be_as_deep_as_the_parser_reads_and_no_deeper() {
    // `C0(0)` has two levels, as a number is one, and each constructor around it adds another.
    let types = |levels: usize| {
        let last = levels - 2;
        let mut types = String::from("enum C0 = C0(n: Nat);");
        for n in 1..last {
            types.push_str(&format!(" enum C{} = C{}(C{});", n, n, n - 1));
        }
        format!(
            "{} enum C{} = C{}(c: C{}) where 1 == 1; enum H = H(x?: C{});",
            types,
            last,
            last,
            last - 1,
            last
        )
    };
    let deepest = constructo_runtime::limits::MAX_DEPTH as usize;
    let limit = crate::DEFAULT_VALUE_LIMIT;
    assert!(declaration_errors(&types(deepest), limit).is_empty());
    let found = declaration_errors(&types(deepest + 1), limit);
    assert!(
        found.len() == 1 && found[0].contains("is nested more than 200 levels deep"),
        "{:?}",
        found
    );
}

#[test]
fn the_where_of_a_small_part_of_a_large_default_is_tried() {
    let limit = crate::DEFAULT_VALUE_LIMIT;
    // Without a clause the size does not matter.
    let none = format!("{} enum H = H(x?: L13);", large_types());
    assert!(declaration_errors(&none, limit).is_empty());
    let part = |clause: &str, holder: &str| {
        format!(
            "{} enum Big = Big(l: L13, n: Nat) where n == 0; enum Small = Small(n: Nat) where {}; {}",
            large_types(),
            clause,
            holder
        )
    };
    let beside = "enum H = H(x?: { l: L13, s: Small });";
    assert!(declaration_errors(&part("n == 0", beside), limit).is_empty());
    // A clause that fails is reported, even after one that could not be tried, and for each part that it is in.
    let after = "enum H = H(x?: { b: Big, s: Small }, y?: Small);";
    let found = declaration_errors(&part("n > 0", after), limit);
    assert!(
        found[0].starts_with("Argument x cannot be optional, as the default of Small fails its where clause: n > 0"),
        "{:?}",
        found
    );
}

#[test]
fn a_type_with_a_where_that_is_shared_is_only_tried_once() {
    // There are 2^100 paths to `Small` through the records.
    let mut types = String::from("enum Small = Small(n: Nat) where n == 0; enum E0<T> = E0(T);");
    for n in 1..=100 {
        types.push_str(&format!(
            " enum E{n}<T> = E{n}(E{p}<{{ a: T, b: T }}>);",
            n = n,
            p = n - 1
        ));
    }
    types.push_str(" enum H = H(x?: E100<Small>);");
    assert!(declaration_errors(&types, crate::DEFAULT_VALUE_LIMIT).is_empty());
}

#[test]
fn an_optional_part_with_no_default_is_reported_once_at_its_declaration() {
    let types = "enum Event = Event(title: String, when?: Date);\nconst birthday = Event(\"x\");";
    let source = |name: &str, text: &str| crate::Source {
        name: name.to_string(),
        text: text.to_string(),
    };
    let check = |prelude: bool, type_check: bool| {
        let mut sources = vec![source("a.types", types), source("a.values", "Event(\"a\");")];
        if prelude {
            sources.insert(0, crate::prelude_source());
        }
        let options = crate::CheckOptions {
            type_check,
            ..Default::default()
        };
        let found = crate::check_sources_with(&sources, &options).diagnostics;
        found.iter().map(|d| d.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(
        check(true, true),
        [
            "ERROR: Argument when cannot be optional, as type Date has no default value; use Option<Date> (a.types, \
          line 1, col 35)"
        ]
    );
    assert_eq!(
        check(false, true),
        ["ERROR: Argument when cannot be optional, as type Date has no default value (a.types, line 1, col 35)"]
    );
    assert!(check(true, false).is_empty());
}

#[test]
fn a_default_over_the_limit_is_an_error_only_where_it_is_left_out() {
    // The clause is not one that the default has to pass, as its size would then matter to the declaration.
    let types = "enum Big = Big(a: Nat, b: Nat);\nenum W = W(n: Nat, big?: Big) where n > 0;";
    let source = |name: &str, text: &str| crate::Source {
        name: name.to_string(),
        text: text.to_string(),
    };
    let options = crate::CheckOptions {
        default_limit: 2,
        ..Default::default()
    };
    let check = |value: &str| {
        let report = crate::check_sources_with(&[source("a.types", types), source("a.values", value)], &options);
        report.diagnostics.into_iter().map(|d| d.message).collect::<Vec<_>>()
    };
    assert!(check("W(1, Big(2, 2));").is_empty());
    assert!(check("W(1);")[0].starts_with("The default value of Big has more than 2 nodes"));
}

#[test]
fn an_error_while_a_where_is_evaluated_is_reported_with_its_conjunct() {
    let found = validation("enum P = P(n: Nat, d: Nat) where n / d < 10;", "P(1, 0);");
    assert!(found.contains("n / d < 10, which cannot be evaluated: "), "{}", found);
}

#[test]
fn a_query_validates_the_values_that_it_is_given_and_not_those_that_it_makes() {
    let types = "enum Span = Span(lo: Nat, hi: Nat) where lo < hi;";
    let made = "#values.map(|_| Span(2, 1))";
    assert_eq!(typed_ok(types, "Span(1, 2);", made), "Span(2, 1);");
    let e = typed_err(types, "Span(2, 1);", "#values.count()");
    assert!(e.contains("Span fails its where clause: lo < hi"), "{}", e);
}

#[test]
fn a_where_that_compares_self_does_not_depend_on_how_the_arguments_are_written() {
    let types = "enum P = P(x?: Nat) where self == P(0);";
    for value in ["P();", "P(0);", "P(x: 0);"] {
        assert_eq!(validation(types, value), "", "{}", value);
    }
}

#[test]
fn a_low_infer_limit_does_not_change_which_values_pass_a_where() {
    let types = "enum Pair<T> = Pair([T], other?: [T]) where self.0 == other;";
    let source = |name: &str, text: &str| crate::Source {
        name: name.to_string(),
        text: text.to_string(),
    };
    let options = crate::CheckOptions {
        infer_limit: 1,
        ..Default::default()
    };
    let report = crate::check_sources_with(
        &[
            source("a.types", types),
            source("a.values", "Pair([]); Pair([1], [1]);"),
        ],
        &options,
    );
    assert!(report.diagnostics.is_empty(), "{}", report.diagnostics[0].message);
}
