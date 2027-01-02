# Change Log for Constructo

Following the style in https://keepachangelog.com/en/1.0.0/

## Unreleased

### Breaking changes

- Every field and parameter of a constructor must be given, unless its declaration marks it as optional with `?:`, as in
  `enum Server = Server { host: String, port?: Nat };` and `enum Image = Image(String, width?: Nat, alt: String);`.
  Before, any named parameter of a tuple could be left out, so a schema whose values leave some out has to mark those
  parameters. The error is `Missing argument alt in Image`. The reasons are in
  [decision 72](docs/decisions/0072-a-part-of-a-constructor-is-mandatory-unless-it-is-marked-optional.md).
- An optional part whose type has no default that can be used is an error where it is declared, whether or not anything
  leaves it out. So `when?: Date` is refused, and so is `x?: T`, where `T` is a type parameter. Use an `Option`.
  It is also an error if the default is too large or too deep for its `where` clause to be tried, and the message then
  starts with `Cannot tell whether`.
- An untyped `query` that asks for a field that a constructor does not give now says that the field may have been left
  to its default, and to supply the types. It said that the record has no such field.
- Code that `codegen` generated has to be generated again. In the API of `constructo-runtime`, `codec::arguments` takes
  whether each parameter is optional with its name, `codec::no_default` takes the whole name of the part, such as
  `argument width`, `codec::enter_default` replaces `codec::spend`, `codec::NoDefault` has the new variant `TooDeep`,
  and `validate::Body::Record` and `validate::Body::Tuple` say whether each part is optional. `Field` and `Parameter` of
  the syntax tree have the new field `optional`, and `Tok` the new variant `QuestionColon`.
- In the API of the crate `constructo`, `codegen::model::Field` and `codegen::model::Parameter` have the new field
  `optional`.

- A typed `query` refuses a value whose parts do not have one type, which it wrote although `check` refuses it. With
  `enum Pair<T> = Pair(T, other: T);`, these are now errors: `Pair(1, "a")`, `[Some(1), Some("a")]`, an array or a
  `collect` of values of two enums, and `Some(1) == Some("a")` before any value is read. It is reported before the query
  runs if the types show it, and otherwise when the value is built. This holds in a `where` too, so a types file whose
  clause builds such a value is refused.
- In a typed `query`, `update` keeps the type of a value that the query made, as it does of one from the data. So
  `Pair(1, 2).update(|p| p.other = 2.5)` and `{ a: 1 }.update(|r| r.a = "x")` are now errors.
- In a typed `query`, the numbers in a value that the query made have the kinds that its type gives them. Where `n` is a
  `Nat` and `f` a `Float`, `Pair(v.n, v.f).0 + 0.5` was an error and is now a `Float`, while `Pair(v.n, 2.5).0 + v.n`
  was a `Nat` and is now an error, as is `Some(v.n) == Some(v.f)`, which compared the text.
- A typed `query` whose answer depends on a type that is too large to work out stops with an error that starts with
  `Cannot tell whether`. Give `--type`, or raise `--infer-limit`. This is so for whether the parts of a value agree,
  whether the new value of an `update` or a part of a constructor fits its place, and the kind of a number. The last
  could give a wrong result: the `1` of `[1, 2.5]` in such a value was taken for a `Nat`, so `/ 2` gave `0` and not
  `0.5`.
- A number that is written inside a value no longer adapts to what the whole is compared with, so where `f` is a
  `Float`, `Some(v.f) == Some(1)` and `{ a: v.f } == { a: 1 }` are errors, also when `f` holds a whole number. They were
  errors only when it did not. Write `Some(1.0)`. The reasons are in
  [decision 73](docs/decisions/0073-a-literal-widens-only-where-its-place-asks-for-it.md).
- `as Float` in a `query` or a `where` keeps a whole number exactly and adds `.0`, and so does a whole number that is
  written where a `Float` is asked for. It was rounded to the nearest `f64`, so where `f` holds `9007199254740993`,
  `v.f == 9007199254740993` was false. A large number is now written in full, and not as `1.0e26`, and one that
  is too large for an `f64` can be cast, though arithmetic on it is still an error.
- The branches of an `if` or a `match` in a typed `query` may not hold numbers of different kinds in the same place, so
  `if c then [v.n] else [v.f] endif` is refused if the types show it. Its elements were a `Nat` or a `Float` by the
  branch that was taken. A branch that is itself a written number still adapts to the others.
- `null` has the type of `None` in a typed `query`, an `Option`. So the branches `{ round: true }` and `{ round: null }`
  are refused, as they are with `None`. Write `{ round: Some(true) }`.
- Where the types say that a number is a `Float` or an `Int`, it is not an index or a count for `take` and the like, and
  a `Float` is not a number of days for `add_days`, however it is written. It was refused only with `--type`, or if the
  text showed it. Cast it, as in `xs[v.f as Nat]`.
- In the API of `constructo-runtime`, `query::eval::Typing` has the new field `must_tell`.

### Added

- A field of a record with a constructor can be optional, and then takes the default of its type where it is left out,
  as an argument of a tuple does. `query`, `convert` and generated code all follow this. A record without a constructor
  has no optional fields.

### Fixed

- Generated code did not count the default of a part that was left out towards `max_depth`, so it could read a value
  that it then refused to write. The default is now `Nesting is too deep` where the value would be if it were given.
- A typed `query` hardly checked the constructors that it built values with, so `Box { w: 3.0 }` was written for
  `enum Box = Box { w: Float, h: Float };`, although `check` refuses it. A constructor that is used in the wrong form,
  without a field or argument that it requires, with too many arguments or one given twice, or with a part of the wrong
  type, is now an error. It is reported before the query runs, or when the constructor is built if the type of the part
  is not known until then. This holds in a `where` too, so a types file whose clause builds such a value is refused.
- A number that `update` puts in a field, and that is written as arithmetic or with a `-`, is checked against the type
  of the field before the query runs, and not only when a value arrives.
- With `--type`, `query` refused an array, or an `if` or a `match`, whose values hold numbers of different kinds in the
  same place, such as `[[v.n], [2.5]]`, although `check` accepts it. The numbers now widen, as they do without `--type`.
- `update` refused to put a const from the data in a field of the type `Date`, `TimeOfDay`, `DateTime` or
  `OffsetDateTime`, though the const was of that type.
- With `--type`, the `..base` of a constructor is refused before the query runs if it is of another type, as is one
  that supplies a field of the wrong type where the type of the whole is known.

## v0.4.0 - 2026-12-27

### Breaking changes

- In the API of `constructo-runtime`, `query::eval::Item` has the new field `parts`, which records where the parts of
  a value that the query built came from, with the new types `Origin` and `Parts`. Code that builds an `Item` gives
  `parts: None` for a value read from one source.

### Fixed

- In `query`, an error at a part of the input that was inside a value the query built, such as a child that the
  closure of `walk_match` gives, an element of an array literal, a field of a record literal, an element of
  `collect()` or the part of a value that `update` did not change, named `<query>` with the position of the part in
  its input file. It now names that file, so `#values.walk_match(|n| [n.yes, n.no])` reports a missing field at the
  answer in the values file where it is.

## v0.3.0 - 2026-12-26

### Breaking changes

- In `query`, a string has no `len()`, which counted its bytes though many who write it expect characters, and
  `s.len()` is now an error that names the replacements. Use `char_count()` for the code points of a string and
  `byte_len()` for the bytes of its UTF-8, which are new. Arrays keep `len()`.
- A typed `query` is checked much more thoroughly before it runs: the operands of every operator, the arguments of
  methods, conditions, guards, indexes and literal patterns must fit the types. So a query such as
  `e.name < e.count` is now refused even where no value would have reached the mistake. So are branches of an `if`,
  arms of a `match` and elements of an array that differ in type, such as `if c then e.names else e.name endif`.
- `constructo-runtime`, and so the programs that use generated code, needs Rust 1.82 or later, and `constructo` needs
  Rust 1.88 or later. Both crates now declare it.
- `Regex` is the name of a basic type, so a schema that declares its own type, constructor or type parameter of that
  name has to rename it.
- In the API of `constructo-runtime`, `ValueKind` has the new variant `Regex`, `ValueKind::literal` gives a
  `LiteralError` rather than a temporal error, and the token `Tok::Temporal` is now `Tok::Fenced`.
- Also in the API of `constructo-runtime`, `Variant` has the new field `where_clause`, and `Tok` the new variant
  `Where`.
- The code that `codegen` generates reserves the name `SchemaType`, so a type of that name is `SchemaType_` in Rust.
- In the API of the crate `constructo`, `codegen::rust::Defaults` has the new field `validate`,
  `codegen::model::Constructor` the new field `condition`, and `Config` the new field `codegen`.

### Fixed

- In `query`, arithmetic on a value from the data and a whole number that is written, such as `v.price * 2`, was taken
  to give a `Nat` or an `Int`, so that `v.price * 2 > 1.5` was refused where `price` is a `Float`.
- In a typed `query`, `==` compared the arguments of a constructor as they were written, so that `P(0)` was not equal
  to `P(x: 0)` or to `P()`. It now compares the parameters, with their defaults.
- A typed `query` took a type called `Bool` or `Option` that a types file declares to be that of the prelude, so that
  an `update` could put `true` in it. Only the types of the prelude are treated as such now.
- `query` refused a `flat_map` or a `walk_match` whose closure writes a constructor with an array, such as
  `Ns[1]`, though it can flatten one.

### Added

- `query` has `-r`, `--raw-output`, which writes no `;` after a result and writes a string, date, time or regex result
  as its bare text, and `-0`, `--output0`, which ends each result with a NUL character.
- `-c` is a short form of `--compact`, for `query` and `convert`.
- A constructor may have a `where`, an expression of the query language that its values must satisfy, as in
  `Span(lo: Nat, hi: Nat) where lo < hi`. It is type-checked when the types file is read. `check`, `convert` and `query`
  validate the values that they read against it, and consts are validated when their types file is read.
- The code that `codegen --lang=rust` generates checks `where` clauses, with the evaluator that `check` uses. Its types
  have `validate()`, its codec has `validate`, and its readers validate what they read, unless `--no-validate` or
  `validate = false` in the new table `[codegen]` of the settings file says otherwise.
- `constructo-runtime` has the module `validate`, and `codec::Error` has `note()`. It now depends on `num-bigint` and
  `num-traits`, which the numbers of a `where` need.
- `Regex`, a basic type of patterns in I-Regexp (RFC 9485), written `Regex@"…"`, `Regex@r"…"` or `⫽…⫽`, in values,
  types and queries. A pattern is checked when it is read. `constructo-runtime` now depends on the `regex` crate to
  match them.
- In `query`, `=~` matches a string against a regex, and is always followed by how much has to match: `full`,
  `substring`, `prefix` or `suffix`, as in `s =~ full ⫽[0-9]+⫽`.
- Raw strings, `r"C:\dir"` and `r#"say "hi""#`, in values, types and queries. A backslash in one is only a backslash,
  and the `#`s let it hold a quote. They are also allowed after the `@` of a date or time, as `Date@r"2026-12-03"`. A
  raw string is only another spelling of the same string, so writing the values again uses escapes. The reader of
  streams in `constructo-runtime` knows them, so a `;` in a raw string does not end a value.
- In `query`, `and` and `or` are the words of `&&` and `||`, and `not(e)` means `!(e)`. None of the three words is
  reserved, so a field or a variable can still have one of these names.
- In `query`, `in` asks whether a value is in an array or a range, `xs.contains(x)` says the same, and the ranges `a..b`
  and `a..=b` may be on the right of `in` or the receiver of `contains`. `(a..b).iter()` gives the elements of a range
  of whole numbers.

## v0.2.1 - 2026-12-12

### Added

- `query` has `walk_match`, which walks a recursive value to a depth that the query does not know: its closure takes a
  node to the array of its children. A walk may visit at most `--walk-factor` times the number of nodes of the value
  that it started from, which is 2 by default, and the values that a walk holds waiting to be visited may not have more
  nodes than that between them (decision 67).

`constructo-runtime` has no changes. It takes the version 0.2.1 because the two crates are released together with one
version.

## v0.2.0 - 2026-12-08

### Breaking changes

- `Date`, `TimeOfDay`, `DateTime` and `OffsetDateTime` are basic types, and their names are reserved, as `Nat` is. A
  schema that declares a type, a constructor or a type parameter with one of these names must rename it
  (decision 63).
- `ValueKind` in `constructo-runtime` has four new variants, `Date`, `TimeOfDay`, `DateTime` and `OffsetDateTime`, so a
  `match` on it that names every variant must handle them. It is not `#[non_exhaustive]` (decision 65).

### Added

- Date and time literals: `Date@"2026-12-03"`, `TimeOfDay@"14:30:00"`, `DateTime@"2026-12-03T14:30:00"` and
  `OffsetDateTime@"2026-12-03T14:30:00Z"`, with the text of TOML 1.1.0. A date or time that does not exist, a fraction
  of more than 9 digits and a leap second are errors of the syntax, and an `@` after any other name is reserved
  (decisions 63 and 64).
- `check` checks the four types, with no widening between them. A `TimeOfDay` that is left out is midnight, and a
  `Date`, a `DateTime` or an `OffsetDateTime` has no default: `Type Date has no default value` (decision 66).
- `convert` keeps the text of a date or time in `json-exact` and `xml`, and writes the canonical RFC 3339 string in
  `json-typed`, reading back every spelling that the literal accepts.
- `query` has the literals in expressions and patterns, comparison by value, where an `OffsetDateTime` compares by
  its instant, the parts as methods, such as `year()` and `offset_minutes()`, arithmetic such as `add_months(n)`, which
  clamps to the end of the month, and the differences `days_since` and `seconds_since`.
- `constructo-runtime` has the module `temporal`, with the four types, which have no dependencies, and `Value` has
  `as_date()`, `as_time_of_day()`, `as_date_time()` and `as_offset_date_time()` (decision 65).
- The code that `codegen --lang=rust` generates reads and writes the four types, in their canonical form.
- The file of adoptions has `[rust.basic.X]`, which adopts a basic type, such as `Date` as a type of jiff or `Float` as
  an exact decimal, for every use in the run. Its functions meet the codec at a `Literal<K>` of the runtime's new
  module `literal`, which holds the whole of the value: the text, as `1.50` or a `Nat` too big for a `u64`, and the
  parsed value. A bare primitive, as `u32`, is written as `::std::primitive::u32` (decision 62).

### Changed

- The errors of the file of adoptions quote a path as the file writes it, and not as it is written into the generated
  code.

## v0.1.3 - 2026-12-02

### Added

- `constructo-runtime` reads the values of a stream one at a time with `codec::Reader`, which wraps a `BufRead` and
  hands back each value as soon as its `;` has arrived, without reading past it. It has `read`, `into_inner` and an
  `Iterator` impl. Lines and columns are those in the whole stream, an error in one value does not stop the reader, and
  `set_max_value_bytes` sets an optional limit on the size of a value, which has no default (decision 60).
- The code that `constructo codegen --lang=rust` generates has `Codec::reader`, a typed reader built on it, whose
  `read::<T>()` names the type of each value and whose `values::<T>()` is an iterator. `Reader` is a name that the
  generated code adds, so a declared type called `Reader` is renamed, as `Codec` is (decision 60).
- `Value` in `constructo-runtime` has `as_option()`, which accepts `None`, `null` and `Some(x)`, and their full names,
  and gives the value inside, with the messages of `check` for a `Some` or a `None` with the wrong body (decision 61).

## v0.1.2 - 2026-11-29

### Added

- `Value` in `constructo-runtime` has `require_field_mut(name)` and `as_array_mut()`, for changing a tree of values in
  place without generated code. They check as `require_field` and `as_array` do, with the same errors, and give a
  mutable reference (decision 59).

## v0.1.1 - 2026-11-28

### Added

- `Value` in `constructo-runtime` has accessors for reading a tree of values without generated code. The lookups
  `tag()`, `members()` and `field(name)` return an `Option`. `require_field(name)` and the conversions `as_str()`,
  `as_array()`, `as_bool()`, `as_u64()`, `as_i64()` and `as_f64()` return a `Result`, whose error says what was
  wrong and where, in the words of `check` (decision 58).

## v0.1.0 - 2026-11-27

### Added

- The `constructo` command-line tool, with the subcommand `constructo check [--stdin] FILES...`. It is a thin layer
  over a library crate, whose entry points are `check_sources` and `check_sources_with`.
- `constructo check` checks data-type declarations. It parses types files with a hand-written lexer and parser, and
  then checks for duplicate types, constructors, fields and type parameters, names that clash with the basic types
  (`Nat`, `Int`, `Float`, `String`), unknown type names, generic arity, and unused type parameters. All the inputs
  share one namespace, and the order of declarations does not matter.
- Type parameters may start with an underscore, e.g. `<_T>`, to mark them as intentionally unused.
- Diagnostics have the form `ERROR: <message> (<file>, line L, col C)`, with `<stdin>` for standard input. A duplicate
  also says where the name was first declared. The exit code is 0 for success, 1 if the inputs contain errors and 2
  for usage or I/O problems.
- The standard prelude (`enum Bool = False, True;` and `enum Option<T> = None, Some(T);`, and the consts below) is
  loaded by default by `constructo check`; `--no-prelude` disables it. The library exposes it as `PRELUDE` and
  `prelude_source()`.
- `constructo check` is silent on success. `--verbose` (`-v`) reports each input as `OK: <name>` or
  `FAILED: <name>` (`<stdin>` for standard input, never the prelude) and ends with `OK: checked N file(s)` when
  everything passed.
- A syntax error stops the run, and names the enclosing enum when it is known, e.g.
  `ERROR: Expected comma or semi-colon (f.types, line 3, col 1); in enum Shape`.
- `constructo check` classifies each input by its first token as data-types (`enum` or `const`, or no tokens) or
  data-values, and checks that a data-values file is well-formed, reporting the file name and location of any syntax
  error. In verbose mode each input is reported with its kind, e.g. `OK: prod.values (data-values)`.
- The parser rejects input nested more than 200 levels deep instead of overflowing the stack. The limit is on the
  height of the tree, which includes the levels that a postfix `?` adds, as well as on the depth of the calls.
- `constructo check` type-checks data-values against the data-types that come before them on the command line (and
  the prelude). Constructors must exist and have the declared shape, records must have exactly the declared fields,
  and the type parameters of generic enums are unified across a top-level value. Numbers widen from Nat to Int to
  Float, and `[1, 2.5]` has type `[Float]`. Untagged top-level values are checked for internal consistency. The first
  type error stops the run. See decisions 9 to 11.
- The options `--no-type-check` (only check that values are well-formed), `--no-widening` (numbers must have exactly
  the expected type) and `--continue` (carry on with the next value after a type error).
- In verbose mode a type-checked values file is reported as `OK: prod.values (data-values, type-checked)`.
- Library modules for the lexer, syntax tree, parser, validation and type-check, with `CheckOptions` to choose the
  options and `Report` to describe the outcome for each source.
- `tests/functest.sh`, driven by the examples in `syntax/examples/`.
- Const definitions in types files, `const name<Params>: Type = value;`, which may be interleaved with enums and come
  in any order. See decisions 12 to 16.
  - A const gives a name to a value. Its value is checked against its declared type with the checker used for values
    files, and a values file can refer to a const by name, and so can the definition of another const.
  - A const name starts with a lower-case letter or `_` (decision 35), so a bare name in a values file is a constructor
    if it starts with a capital letter and a const if it does not, with no lookup. A const cannot be a duplicate of
    another const. It may be spelt like an enum type, apart from its first letter.
  - A const may refer to another only with `constructo check --allow-refs`. Without the option such a reference is an
    error, and with it a circular definition is. References to the consts of the prelude are always allowed.
  - A const may have type parameters, as in `const none<T>: Option<T> = None;`. Each use gets its own type arguments,
    and the value is checked with the parameters as unknown types, so `Some(1)` is not an `Option<T>`.
  - The type of a const may be left out and is then inferred from its value: `const count = 10;` is a Nat and
    `const nothing = [];` is `[T]` for any `T`. Only the type of the const is exact, and a reference still widens. A
    const without a type may not have type parameters. A type of more than 10,000 nodes is refused, and
    `--infer-limit=N` changes that limit.
  - The type of an untagged object is written like the object, with a type in place of each value, e.g.
    `const x: { left: String, right: String } = { left: "hand", right: "heart" };`. A record type is closed, its
    fields may be in any order, and it never converts to or from a tagged record.
  - In verbose mode the consts of a file are listed with their types, marking the inferred ones, e.g.
    `const count: Nat (inferred)`.
  - The grammar files, the diagrams and `syntax/grammar.md` describe consts, and `ConstRef` in the data-values grammar.
- The standard prelude declares the consts `null`, `true` and `false`, as `const null<T>: Option<T> = None;`,
  `const true: Bool = True;` and `const false: Bool = False;`. Under `--no-prelude` they are unknown.
- Named parameters and arguments for tuple constructors. See decisions 17 and 18.
  - A parameter may be given a name, as in `enum Image = Image(String, String, hOffset: Nat, alignment: String);`.
    Unnamed parameters come first and can only be bound by position. Named parameters can be bound by position or
    by name, and names are per constructor.
  - An argument list has its positional arguments first, followed by named arguments in any order, as in
    `Image("a.jpg", "A", alignment: "left", hOffset: 100)`. A parameter can be bound only once, and an unknown name
    is an error. Names affect only the matching of arguments to parameters, not the types. A mismatch for a named
    parameter says which argument it is for, as in `Expected Nat for argument hOffset but found String`.
  - A named argument may be left out, and then takes the default value of its type: `0` for `Nat` and `Int`, `0.0`
    for `Float`, `""` for `String`, `[]` for an array, the defaults of the fields for a record, and the first
    constructor of an enum with the defaults of its fields. Unnamed parameters must still be supplied. It is an error
    if the default is recursive (`Type List<T> has no default value`), if its type is not known, or if it has more
    nodes than `--default-limit=N` allows (10,000 by default; the library option is `CheckOptions::default_limit`).
  - The grammar files, the diagrams and `syntax/grammar.md` describe `NamedParameter` and `NamedArgument`, and
    show that named ones come after unnamed ones.
- A postfix `?` on a type is shorthand for `Option` (decision 19): `Nat?` is `Option<Nat>`, `[Nat]?` is
  `Option<[Nat]>` and `Nat??` is `Option<Option<Nat>>`. It applies to the whole type before it, it is only sugar so it
  needs an `Option` to be declared (the prelude has one), and messages show `Option<Nat>`. An `Option` parameter that
  is named may be left out, as it defaults to `None`.
- An experimental postfix `?` on a value is shorthand for `Some`: `0?` is `Some(0)` (decision 20). It is a syntax
  error unless it is switched on, with `constructo check -x` for every experimental feature or `-x=some-query`
  (`--experimental`) for this one. The option's value must be given with `=`, it can be repeated, and an unknown name
  is a usage error. The library has `CheckOptions::experimental`, and `parse_file` and `syntax_error` take an
  `Experimental` argument. The grammar files, the diagrams and `syntax/grammar.md` show both.
- A configuration file, named with `constructo check --config=PATH` (decision 21). It is in TOML, with the tables
  `[global]`, `[experimental]` and `[check]`, and a key is the long form of the option without the `--`, such as
  `allow-refs` or `infer-limit`. An option on the command line overrides the file, which overrides the built-in
  default. There is no search for a file, and `--config` can be given once, before or after the subcommand.
  - Every problem is an error with exit code 2, in the usual form `ERROR: <message> (<file>, line L, col C)`: an
    unknown key or table (the message lists the known ones), a value of the wrong type or out of range, and an error
    in the TOML itself. A file that cannot be read is also exit code 2.
  - The library has the `config` module, with `Config::parse` and `Config::check_options`, so a program that embeds it
    can read the same file. The format is described in `docs/specs/config-file.md`.
- `constructo check --print-config` prints the settings that the run would use, after the defaults, the file and the
  options have been combined, as a TOML file with a comment on each key, and exits without checking anything. It is
  a template for a configuration file and `--config` reads it back.
- Every boolean option has a negative form, and the last one given wins: `--verbose` and `--no-verbose`, `--prelude`
  and `--no-prelude`, `--type-check` and `--no-type-check`, `--widening` and `--no-widening`, `--continue` and
  `--no-continue`, and `--allow-refs` and `--no-allow-refs`. So an option can undo a setting from the configuration
  file. `--no-experimental`, with an optional `=FEATURE`, switches experimental features off, and it and `-x` apply
  in order, feature by feature.
- The dependencies `serde` and `toml`, for reading the configuration file.
- Array variants (decision 22): a variant may hold an array of one type, as in `enum Users = Users[User], NoUsers;`,
  with values written `Users[u1, u2]` or `Users[]`. It is a different form from `Users([User])`, and a value of one is
  not accepted for the other (`Constructor Users takes an array`). The brackets of a declaration hold exactly one
  type, so `Users[A, B]` and `Users[]` are syntax errors, and the type parameters of a generic enum, as in
  `enum JoinList<T> = Items[T], Join[JoinList<T>];`, are unified across the elements. The default of an array is the
  empty array. The grammar files, the diagrams and `syntax/grammar.md` show `ArrayBody` and the array form of `Tagged`.
- A UTF-8 byte order mark at the start of a types file, a values file, standard input, a configuration file or a
  project-file is removed, as `rustc` does for a source file, so that an editor that adds one does no harm. The first
  character that is left is at line 1, col 1. Before this it was a syntax error in a types or values file.
- Projects (decisions 24 to 30). A project is a folder with a project-file `constructo.toml`, which gives its name,
  the types files that belong to it (`include` and `exclude` globs) and the other projects that it imports. The format
  is in `docs/specs/project-file-format.md`.
  - `constructo check --project=FOLDER` checks the types files of the project, and of every project it imports, before
    the files on the command line. A project-file is strict, and a problem with it is an error with exit code 2 at the
    offending value in `constructo.toml`.
  - An `[[import]]` says where a project is with exactly one of `path`, `builtin` and `repo`, and may put it into a
    `group`. Imports are loaded to any depth, each project once, and a cycle, a name that does not match and two
    projects with one name are errors.
  - Names are resolved in the project that writes them (decision 25, `docs/specs/resolving-identifiers.md`). A name
    may be bare, `group::Name` or `com.example.project::Name`, in types and in values. Imports are not transitive for
    names. Two projects of one group, the project itself and the prelude included, may not declare one name: the later
    declaration is a duplicate, found when the projects are loaded and not at a use (decisions 31 and 32). A message
    shows a name in full when a bare one would be unclear.
  - An `[[import]]` can `hide` names of the project it brings in and `rename` them (decisions 33 and 34). A hidden name
    is not visible through the import and takes no part in the check for clashes, and `[import.rename]` has entries
    `NAME_HERE = "NAME_THERE"`, so the declared name is replaced by the new one. The full name of a project always
    reaches its own declarations. A name that the project does not declare is an error at the entry.
  - The prelude is the built-in project `constructo.prelude` (decision 26), imported into `local` by every project
    unless it imports it itself. `builtin = "constructo:/prelude"` imports it by hand.
  - The version is told by `constructo --version` and by `constructo version`, and by no subcommand option.
  - `constructo project init [FOLDER]` writes a `constructo.toml` with the defaults and a commented example import,
    unless the folder has one already, in which case it is left as it is.
  - `constructo project update [FOLDER]` writes `constructo.lock` (decision 27, `docs/specs/lock-file-format.md`),
    which holds a SHA-256 digest of each file of each imported project, and says what changed. `constructo check`
    verifies the lock, and a changed, added or removed file, or a project with no entry, is an error with exit code 1.
    `constructo check -v` says `verified` for each imported project.
  - `--dev` (`-d`), `--no-dev` and `dev` in `[check]` of a configuration file switch the verification off for the
    projects that are folders on disk (decision 28).
  - A project can come from a git repository, with `repo`, `rev` and `subdir` (decisions 29 and 30). Only
    `constructo project update` fetches: it resolves the `rev` to a commit, puts the files in a cache and records the
    commit in the lock. `constructo check` never uses the network, and loads the project from the commit in the lock
    and the cache. The cache is given by `--cache=FOLDER`, by `cache` in `[global]` of the configuration file or by
    `$CONSTRUCTO_CACHE`, or else is `constructo` under `$XDG_CACHE_HOME` or `~/.cache`, and
    `docs/specs/cache-management.md` says how it is kept. The `git` program does the work, with hooks off, with an
    environment that holds only the variables that are listed for it, and without the git configuration of the user
    except for the clone. Only https, ssh and local repositories are allowed, and ssh is run in batch mode unless the
    user says how to run it. A project from a repository must stay inside its clone, and `--dev` does not make it
    unverified.
  - The library has the `project`, `lock`, `verify` and `fetch` modules.
- The subcommand `constructo convert --to=json-exact [--to-array] [--compact] [-x] [--stdin] FILES...`, which writes
  values as JSON with every kind of value explicit and no types needed (`{"nat": "5"}`, `{"constructor": "Move",
  "record": {...}}`, and so on; numbers keep their text). It converts the first value and warns if more follow, or every
  value into an array with `--to-array`. `--to` is matched exactly, and there is no bare `json`. See
  `docs/specs/convert-command.md` and decision 36. The library has the `convert` module.
- `constructo convert --to=jsonl-exact` writes each value on a line of its own, in the `json-exact` encoding with no
  white space, and every value is converted. The lines are written as they are converted, so the lines before an error
  in a value are written, and an error in the syntax of an input is found before any line. `--to-array` is refused with
  it, and no values give no output.
- `constructo convert --to=json-typed` writes natural JSON in the shapes of serde, which needs the types. The inputs and
  the options are those of `check` (`--project`, `--prelude`, `--widening`, `--allow-refs`, `--infer-limit`,
  `--default-limit`, `--dev`, and the `[check]` keys that go with them). The values are type-checked, and only the ones
  that are converted. `Bool` and `Option` of the prelude are `true`, `false`, `null` and the value, a bare constructor
  is a string, a number in a `Float` slot has a point, an omitted argument is written as its default, and a const is
  replaced by its value. `Some(None)` is refused. See `docs/specs/convert-command.md` and decision 37.
- `constructo convert --to=jsonl-typed` writes each value as a line of `json-typed`, as it is converted, with the
  inputs, options and settings of `json-typed`. Every value is converted and so type-checked, the lines before an error
  in a value are written, an error in the types or the syntax is found before any line, `--to-array` is refused, and no
  values give no output.
- `constructo convert --to=xml` writes every value of every input as one XML document whose root is `values`, so it is
  always a list and has no `--to-array`. It keeps the kind of every value and the text of its numbers, as `json-exact`
  does, and needs no types. The text of a literal or a name is an attribute (`<nat value="5"/>`,
  `<constructor name="Quit"/>`), so there is no text content, and a tab, a newline and a carriage return in a string are
  written as `&#9;`, `&#10;` and `&#13;`. A string with a character that XML 1.0 cannot hold, such as U+0001, is an
  error. No values give `<values/>`. See `docs/specs/convert-command.md` and decision 40. The library has the `xml`
  module.
- `constructo convert --from=xml` reads back what `--to=xml` writes, and writes the values as text. The root must be
  `values`, and each element is a value with exactly the attribute and the children of its kind, in strict form and with
  positions. The reader is a parser of our own for a small subset of XML 1.0: it refuses a DOCTYPE, CDATA, processing
  instructions, text between elements, namespaces, and any entity but the five that XML defines, so nothing is declared
  or expanded. A literal tab, newline or carriage return in an attribute value is refused, since an XML parser would
  read it as a space and change the string. `<values/>` is no values. See `docs/specs/convert-command.md` and decision
  41. The library has the `xml_tree` and `xml_back` modules.
- `constructo convert --from=json-exact` and `--from=jsonl-exact` read back what `--to` writes, and write the values as
  text. Exactly one of `--to` and `--from` is given. The reading is strict, with positions: an object is a value, an
  array in a `json-exact` document is a list of values, a line of `jsonl-exact` is an object, and a number is a string
  whose text is a literal of its kind. The values are written as the run goes, in the 80-character layout, or one to a
  line with `--compact`, and the run stops at the first problem. A file of `json-typed` gets a note saying what it may
  be. See `docs/specs/convert-command.md` and decision 38. The library has the `json`, `exact` and `values_text`
  modules and `convert_from_source`.
- `constructo convert --from=json-typed` and `--from=jsonl-typed` read back what `--to=json-typed` and
  `--to=jsonl-typed` write, as the values of the type that `--type=TYPE` gives, which may be any type, such as
  `Shape`, `[Shape]` or `Option<Shape>`, in the root project. The types come from `--project` and from the files that
  come first, up to the first file that is JSON or a `--`; only the start of a file is read to tell. A number keeps
  its digits and takes the text of its type, a name is written as the project can write it, and each value is checked
  as `check` checks it. A document is one value and is read whole, and the lines of `jsonl-typed` are read one at a
  time. See `docs/specs/convert-command.md` and decision 39. The library has `convert_typed_back`, `ReadContext`,
  `convert_from_typed_source` and the modules `typed_back` and `typed_files`.
- The output of `convert` that cannot be written, such as to a pipe whose reader has gone, ends the run with exit code
  2, quietly for a reader that has gone, and not with a panic.
- The pretty output of `convert` puts a container on one line if it is at most 80 characters wide, not counting the
  indentation, and spreads it over lines otherwise.
- A diagnostic has a severity. A warning is written as `WARNING: <message> (<file>, line L, col C)` and does not change
  the exit code. The library has `Severity` and `Diagnostic::warning`.
- `constructo query -e EXPR FILES` extracts and transforms values with a Rust-like expression over `#values`, the lazy
  stream of the input values, such as `#values.filter_match(|Move { x, .. }| x)` or
  `#values.map(|c| c.update(|c| c.server.port = 8080))`. It has Rust's iterator adaptors, `filter_match`, field,
  position and index access, patterns, `if` and `match` in an outfix form and in Rust's, struct update, `update`, and
  strict numbers with `as Nat`, `as Int` and `as Float`: unbounded integers, `f64` floats and exact comparison on the
  text. Untyped, it reads its inputs lazily and still type-checks what the expression fixes before any value is read.
  It is typed with a project, `--type` or a types file: every value is checked first, and the types find named
  arguments however they were given, defaults, consts, the kind of a number, and, with `--type`, mistakes in the query
  before the query runs on any value. A typed query may also name the consts of its types in its expressions. The
  query can instead be read from a file with `--expr-file=QUERY_FILE`. See
  `docs/specs/query-command.md`, decision 44, and the query grammar in `syntax/grammar.md`, with its examples in
  `syntax/examples/query/`. The library has the `query` module and `query_typed`, and depends on `num-bigint`.
- The crate `constructo-runtime`, which holds the syntax of data-values, the lexer, the parser, the printer and the
  depth limit, and which generated code depends on. `constructo` and it are a workspace, released at the same version,
  and `constructo` re-exports its modules under their old paths. See decision 46.
- A conformance suite for the syntax, in `syntax/conformance/`, which every runtime must pass: values files and the
  Constructo text or the error that each gives. The Rust runtime passes it. See decision 47.
- `constructo codegen --lang=rust` writes a Rust module with a type for each type of a project and its imports, and a
  codec that reads the text of data-values into them and writes them back, as `shapes::codec().read::<Drawing>(text)`.
  The inputs are checked as `check` checks them, and nothing is written if there is an error. The code needs
  `constructo-runtime`. See `docs/specs/codegen-command.md` and decisions 48 to 54 and 57.
  - The codec reads only the constructors and consts of the run, as the root project names them, and writes the names
    as the root project writes them, or in full. Its settings are the names, the depth limit, the limit on defaults
    and widening. An error has the path in the value and the position in the text.
  - A name that Rust needs changed, such as a keyword or a clash, is a warning. A type that holds itself with other
    arguments, and a const whose value Rust cannot hold, such as a `Nat` too large for a `u64`, are errors with exit
    code 1. A `Nat` or `Int` outside the range of a `u64` or `i64` is refused when it is read.
  - `--out-file=FILE_PATH` replaces the file at once. `--out-dir` is for a language that writes a folder, and is a
    usage error for Rust.
  - `--adopt=FILE_PATH` names a TOML file of the program's own types for some constructors and enums, with the
    functions that convert them, which may refuse a value. See `docs/specs/adopt-file-format.md` and decision 55.
  - serde, Rust items for the consts and default arguments when a program builds a value are not supported.

### Changed

- `convert --from=json-typed`, `--from=jsonl-typed` and a typed `query` write a name that the project cannot write bare
  through a group of the project, as `lib::Circle`, where they wrote it in full, as `com.example.lib::Circle`. A name
  that no group reaches is still written in full, and messages still show names bare or in full. The library has
  `Resolution::written`, `Resolution::write_name` and `ReadContext::write`.
- Every types file must now come before every values file (decision 23). A types file that follows a values file is an
  error, `A types file must come before the values files, but this follows FILE`, with exit code 1. A file with no
  declarations is exempt. Before this a values file saw only the types files that came before it.
- The prelude declares `enum Bool = False, True;` and not `True, False`, so that the default of a `Bool` parameter
  that is left out is `false`.
- Data values are separated by semi-colons, with an optional trailing one. This resolves the ambiguity of a
  constructor followed by a record or tuple. The values examples and grammar are updated.
- `docs/vision.md` diagnostics now include the file name.
- A file is a types file if its first token is `enum` or `const`, or it has no tokens, and a values file otherwise.
- `null` is no longer a literal that the type-checker treats specially. It is the const `null` of the prelude, whose
  type is `Option<T>` for any `T`, so it is unknown under `--no-prelude`. The error "Cannot use null because the type
  Option is not in scope" is replaced by "Unknown const null", and a type error now describes it as, for example,
  `found const null of type Option<_>`.
- A lowercase name in a values file is a value, a reference to a const. It used to be a syntax error.
- `const` is a reserved word, so it can no longer be used as a field name.
