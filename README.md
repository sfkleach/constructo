# Constructo

Constructo is a typed, simple-object data notation that grafts Rust's `enum`
syntax onto JSON-style values. The set of type-definitions plays the role of
a schema but is based on very familiar type-checking principles. 
For example, this definition, `enum Env = Dev, Staging, Prod;`, which we hope is 
immediately readable to Rust programmers, says that an `Env` field can only have
one of those 3 values. 

A more elaborate definition might be for a deployable service:
```
enum Deploy =
    Deploy {
        service: String,
        env: Env,
        replicas: Nat,
        canary: Option<Env>,
    };
```

And this could be instantiated with a term such as:

```
Deploy {
    service: "https://predprod.acme.com/export?format=XML",
    env: Staging,
    replicas: 1,
    canary: Some(Dev)   // or simply Dev?
}
```

A type can also say which of its values are allowed. A constructor may be followed by `where` and an expression that
its values must satisfy, which can compare fields, count and iterate over them, and match strings against regular
expressions, of which `Regex` is a basic type:

```
enum Account = Account { username: String, password: String }
    where username =~ full ⫽[a-z][a-z0-9_]*⫽
    and password.char_count() >= 12;
```

Given `Account { username: "sam", password: "secret" };`, `constructo check` reports the part that is not satisfied:

```
ERROR: Account fails its where clause: password.char_count() >= 12, with password.char_count() = 6
```

followed by where the value is and where the `where` is. See
[where clauses](docs/specs/type-checking.md#where-clauses).

The project provides a Rust library for processing Constructo files and the
`constructo` command-line tool. `constructo check` validates the syntax and
consistency of data-type declarations (duplicates, unknown types, generic
arity and so on), checks data values against those types, and loads a small
standard prelude declaring `Bool` and `Option<T>`. `constructo convert` writes values as JSON, either
with every kind of value explicit (`--to=json-exact`) or in the natural shapes
of serde, using the types (`--to=json-typed`), each as one document or a line to a value, or as
XML with every kind explicit (`--to=xml`). It reads all of these back with `--from`, the typed ones with `--type`;
see the [spec](docs/specs/convert-command.md). `constructo query` extracts and transforms values with a Rust-like
expression over the stream of the input values, such as `#values.filter_match(|Move { x, .. }| x)`, with or without
the types; see the [spec](docs/specs/query-command.md).

`constructo codegen --lang=rust` writes the Rust types of a project, and a codec
that reads data-values into them and writes them back, so that a program can
keep its data in Constructo:

```
constructo codegen --lang=rust --project=shapes --out-file=src/shapes.rs
```

```rust
let drawing: shapes::Drawing = shapes::codec().read(&text)?;
```

The data can only be what the type permits, including its `where` clauses, which
the reader checks, and each type has `validate()` for the values that a program
builds itself. A program can have its own types hold some values with `--adopt`.
The generated code depends on the crate `constructo-runtime`, which reads and
writes data-values and evaluates `where` clauses; see the
[spec](docs/specs/codegen-command.md).

Types can be organised into *projects*: a folder with a `constructo.toml` that
names the project and lists the projects it imports, whether from a folder, from
a git repository at a pinned revision, or built in. `constructo project init`
writes a starting `constructo.toml`, `constructo project update`
records a checksum of every imported project in `constructo.lock`, and
`constructo check --project=FOLDER` verifies it. See the
[formats](docs/specs/project-file-format.md) for the details.

New to Constructo? Start with the [tutorials](docs/teach/README.md). See
[docs/vision.md](docs/vision.md) for the intended use and
[syntax/](syntax/grammar.md) for the grammars and examples. It is open source
under the MIT licence.
