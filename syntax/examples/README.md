# Syntax examples

- `types/valid`, `values/valid`: must parse.
- `types/invalid`, `values/invalid`: must be rejected by the parser.
- A file is a types file if its first token is `enum` or `const` (or it has no tokens), and a values file otherwise.
  Values are separated by semi-colons.
- `types/parses-but-invalid`: grammatical, but must be rejected by the
  post-parse validity check (duplicates, unknown names, wrong arity). The examples
  are checked with the standard prelude loaded, which declares `Bool` and `Option`;
  `redeclares-bool.types` is only valid under `--no-prelude`. The `optional-*` examples have an optional part whose type
  has no default that can be used, which is found by the type-check. Each has a `// expect: <message>` line.

- `types/valid/record-consts.types` and the `record-*` examples show the type of an untagged record.
- `types/valid/generic-consts.types` also shows consts that refer to `null`, `true` and `false` of the prelude.
- `types/valid/inferred-consts.types` has consts without a type. `types/refs/inferred-*.types` have inferred consts that
  refer to one another.
- `types/refs`: consts that refer to other consts. `chain.types` is valid with `--allow-refs` and invalid without it.
  `cycle.types` is invalid with or without it.
- `values/valid`, `values/invalid` are only checked for being well-formed (`--no-type-check`).
- `types/valid/postfix-optional.types` shows the postfix `?` on types, which is shorthand for `Option`.
- `values/experimental`: values that use the postfix `?` on values, which needs `--experimental=some-query` (or `-x`).
  `valid/` is only checked for being well-formed, and fails without the option. `typed/valid` and `typed/invalid` are
  checked against `values/typed/schema.types` in the same way as `values/typed`.
- `values/typed`: values that are checked against `values/typed/schema.types` (and the prelude). `valid/` must pass
  and `invalid/` must fail the type-check, though each invalid file is well-formed.
  Each invalid file has a `// expect: <message>` line, and the functional test requires that exact error.
- `types/valid/array-variants.types`, the `array-variant-*` examples and `values/valid/tagged-array.values` show the
  array variant `Users[User]` and its values `Users[u1, u2]`. `values/typed/valid/tagged-arrays.values` and the
  `*array-variant*` and `*-for-array-variant*` files in `values/typed/invalid` are checked against the schema.
- `project`: folders for `--project=FOLDER`. Each has a `constructo.toml`. `valid/` projects must check. `invalid/` ones
  must be rejected with exit code 2, and the first line of each `constructo.toml` is `# expect: <message>`, which the
  functional test requires the error to start with. `invalid/no-project-file` has no project-file at all.
  `rejected/` has a project whose patterns include a values file, which is exit code 1. `valid/shapes` has a hidden
  folder, a nested project, a values file and a text file, all of which must be ignored, because the types files in
  the first two clash with `circles/shape.types`. `valid/patterns` uses `include` and `exclude`, and
  `valid/imports-only` has no types files.
- `project/valid-imports` and `project/invalid-imports`: projects with `[[import]]`. In each case the project to check
  is the `app` folder or the folder named in the functional test, and the others are its imports.
  `valid-imports/diamond` imports one project through two others, `two-groups` has one project in several groups, and
  `chain` shows that a project is loaded when it is imported indirectly. Each `invalid-imports/CASE/app/constructo.toml`
  has a first line `# expect: <message>`, and the functional test requires that the error starts with it, with exit
  code 2. A cycle, a project name that does not match, two projects with one name, a duplicate import and every kind of
  bad key are there. `rev-without-repo` and `subdir-without-repo` are the keys of a repository without one. Projects
  from a repository need a git repository to be made, so the functional test builds them ("Projects in a repository").
- `project/valid-names` and `project/invalid-names`: projects whose names refer to other projects. `valid-names` shows
  a group, a full name, an import into `local`, two projects with the same names, a group of two projects, a name that
  an import hides, a name that it renames, and a project that is not imported by the one that passes on its const.
  Each `invalid-names/CASE/app/app.types` has a first line `// expect: <message>`, and the functional test requires
  that the error starts with it, with exit code 1. The cases are a name that two imports of one group both declare, a
  name that the project and an import into `local` both declare, a name in a group, a project or group that is not
  known, a project that is not imported, the prelude, a name that is hidden, a hide that names nothing, a hide of the
  wrong import, a renamed name that is used by its old name, a rename of nothing, a rename onto a name that the project
  declares, a rename that makes a clash, and a message that shows a name in full.
- `project/valid-prelude`: projects that override the prelude, which is the built-in project `constructo.prelude` that
  every project imports into `local` unless it imports it itself. `override` imports it into the group `std`,
  `explicit-local` into `local`, `no-group` with no group, and `full-name` uses the default import.
  `invalid-names/prelude-clash` and `override-needs-option` show a project that declares a name of the prelude and one
  that overrides it and then uses the question mark, and `invalid-imports/builtin-*` and `unknown-builtin*` show the
  errors for a built-in project.
- `values/typed/valid/qualified-names.values` and the `unknown-*` examples beside it use `local::`, which is the only
  group that files without a project have.
- The `qualif*` examples in `types/invalid` and `values/invalid` show a qualifier without a name, a dotted name with no
  `::`, and a qualified declaration, which are syntax errors.
- `config`: configuration files for `--config`, which are TOML and not Constructo. `valid/` must load, and `invalid/`
  must be rejected with exit code 2. Each invalid file has a `# expect: <message>` line, and the functional test
  requires that the error starts with exactly that. `precedence/` has the files that the functional tests combine with
  arguments to check that an explicit argument overrides the file.
- `convert`: values for `constructo convert --to=json-exact`, each with the JSON that it must give. `kinds.values` holds
  one of every kind of value and is converted with `--to-array`. `*.compact.json` is the output of `--compact`, and
  `query.values` needs `-x`. `*.jsonl` is the output of `--to=jsonl-exact`. `*.xml` is the output of `--to=xml`, with
  `kinds.compact.xml` for `--compact`, `strings.values` for the strings that need escapes and `empty.xml` for no values.
  The others, such as `types-file.types`, `duplicate-field.values` and `control-character.values` (a string that XML
  cannot write, which only `--to=xml` rejects), must be rejected.
- `convert/back/xml`: inputs for `constructo convert --from=xml`. `handwritten.xml` is read as `handwritten.values`, and
  the `*.xml` files in `convert/` are read as `convert/back/kinds.values`, `kinds.compact.values` and
  `xml/strings.values`. The others, such as `root-value.xml`, `doctype.xml`, `newline-in-value.xml` and `entity.xml`,
  must be rejected, and `late-error.xml` writes the value before the problem first.
- `convert/back`: inputs for `constructo convert --from`, each with the text that it must give. `*.values` and `*.out`
  are the expected output, and `wide.json` has a value that is spread. The others, such as `number.json`,
  `wrong-kind.json`, `typed.json`, `late-error.json`, `half.jsonl` and `array-line.jsonl`, must be rejected, and the
  last three write the values before the problem first.
- `convert/typed/back`: inputs for `constructo convert --from=json-typed` and `--from=jsonl-typed` with the types of
  `convert/typed/schema.types`. `*.values` are the expected output, which `check` accepts with those types, and the
  type that each is read as is `Shape`, except `config.json` (`Config`), `list.json` (`[Shape]`), `floats.jsonl`
  (`Float`) and `options.jsonl` (`Option<Shape>`). `unknown-key.json`, `missing-field.json`,
  `unknown-constructor.json`, `late-error.jsonl` and `not-a-nat.jsonl` (`Nat`) must be rejected, and the last two write
  the values before the problem first.
- `query`: queries for `constructo query`, which are run against `query/shapes.types` and `query/shapes.values`. Each
  `valid/*.query` must give the output in its `// output: ...` line, written with `--compact`, and each
  `invalid/*.query` must be refused before any value is read, with exit code 2 and the error in its `// expect: ...`
  line. They show the forms of the [query grammar](../grammar.md#query-grammar).
- Every values file here is copied into [the conformance suite](../conformance/README.md), in `conformance/examples`
  in the same folders, and a test of `constructo-runtime` fails if a copy is missing or differs. So a new or changed
  values example needs its copy, and its expected result made with `CONSTRUCTO_BLESS=1`.
- `codegen`: examples for `constructo codegen --lang=rust`. `names.types` has the names that Rust needs changed: types
  called like the items of std and like the names that the generated code adds, fields that are keywords or `_`, a
  constructor called like an enum, and a parameter that no field holds; the functional test compiles its output and
  checks its warnings. `shapes/` holds the two projects of the codegen task's scenario, and `shapes.rs` is the output
  for `--project=shapes/shapes`, which the functional test compares with what is generated, so that a change to the
  generated code is seen in review. `shapes/shapes/values/drawing.values` is the scenario's drawing, which the codegen
  harness reads and writes. `names-project/` is a project whose `app` imports `lib` into two groups, one of which
  renames a constructor and a const and hides another, so that the harness reads a name in each form that the project
  reads, and writes it as the project writes it. Each file of `refused/` declares a type that Rust cannot hold, and
  its first line is `// expect: <message>`. `shapes/adopt.toml` is the file of adoptions of the scenario, for
  `--adopt`, and each file of `adopt-invalid/` is a file of adoptions with a mistake, which is checked against the
  scenario, and whose first line is `# expect: <message>`, which the error starts with, with exit code 2.
- `values/typed` is also read by the codegen harness, `tests/codegen-harness`, which has a table of the Rust type of
  each value. A file that is added there has to be added to the table, or the functional test fails.
