# The query command

`constructo query` extracts data from a stream of values and transforms it, with a Rust-like expression over
`#values`, the stream of the input values. This document says what it reads, what the expression can say, what it
writes, and what its exit code means. The design is [decision 44][decision].

[decision]: ../decisions/0044-queries-are-rust-like-expressions-over-a-stream-of-values.md
[task]: ../tasks/done/2026-11-15-query-subcommand/query-subcommand.md

```text
constructo query [-c|--compact] [-r|--raw-output] [-0|--output0] [-x] [--stdin]
                 [--walk-factor=N] (-e EXPR | --expr-file=QUERY_FILE) [FILES]...
constructo query [-c|--compact] [-r|--raw-output] [-0|--output0] [--type=TYPE] [--project=FOLDER]
                 [OPTIONS] (-e EXPR | --expr-file=QUERY_FILE) [FILES]...
```

For example:

```text
constructo query -e '#values.map(|m| m.x)' measurements.values
constructo query -e '#values.filter_match(|Move { x, .. }| x)' moves.values
constructo query -e '#values.map(|c| c.update(|c| c.server.port = 8080))' config.values
constructo query --type=Config -e '#values.map(|c| Config { port: 8080, ..c })' config.types config.values
constructo query --expr-file=moves.query moves.values
```

## Inputs

The query is given with exactly one of `-e EXPR` (or `--expr=EXPR`) and
`--expr-file=QUERY_FILE`, which reads it from a file and suits a longer query
with `//` comments. A diagnostic about a query from a file names `QUERY_FILE`
where it would otherwise name `<query>`, and a query file that cannot be read is
exit code 2. Since the query is an option, every positional argument is an
input. The inputs are the `FILES`, in order, and then the standard input if
`--stdin` is given, named `<stdin>`. A run needs at least one of `FILES`,
`--stdin` and `--project`.

A query is **typed** when it has types: a `--project`, a `--type`, or a types
file among the `FILES`, which is told by the first token of each file. Otherwise
it is **untyped**. The options for the types (`--project`, `--no-prelude`,
`--no-widening` and the others of `check`) are refused, with exit code 2, by an
untyped query, since they would do nothing.

- **Untyped,** the inputs are read lazily: a file is only read, and parsed, when
  `#values` reaches it, so that `#values.take(1)` stops reading early, and a
  later file that cannot be read is never noticed.
- **Typed,** the inputs are those of [the check command](check-command.md), read
  in the same way. The types and every value are checked, as `check` checks
  them, before the query runs, and the first error ends the run. With
  `--type=TYPE`, every value is checked against the type, which is any type of
  the root project, such as `Shape`, `[Shape]` or `Option<Shape>`, as for
  `convert --from=json-typed`. Without it, a value has the type that the check
  infers for it, so that `Pair(1)` of `enum Pair<T> = Pair(T, others?: [T]);`
  is a `Pair<Nat>`, whose omitted `others` is `[]`, and `[1, 2.5]` is a `[Float]`. A
  type that the value leaves open, such as the `T` of `None`, stays unknown.
  Each value is also [validated](type-checking.md#where-clauses) against the
  `where` clauses of the types, with `--type` or without. The values that the
  query makes are not validated against them, so
  `#values.map(|s| Span(9, 1))` writes a value that `check` would refuse.

The query is read, and checked for what it says by itself, before any input is read. A typed query is then checked
against the types once the inputs have been read and checked, and before it runs on any value.

## The language

A query is an expression. It is Rust's expressions with the changes that
decision 44 makes; where it deviates from Rust, the deviation has a name of its
own. How a query is written is given by the
[query grammar](../../syntax/grammar.md#query-grammar), whose examples are in
`syntax/examples/query/`.

- **`#values`** is a lazy iterator over the values of every input, in order. It
  may be used once, and not inside a closure.
- **Iterators** have Rust's adaptors, with Rust's meanings: `map`, `filter`,
  `filter_map`, `flat_map`, `take`, `skip`, `nth`, `next`, `last`, `count`,
  `collect`, `any`, `all` and `find`. `next`, `nth`, `last` and `find` give an
  `Option`, `Some(v)` or `None`. `collect` always makes an array.
- **`filter_match`** is our own: its closure's parameter is a pattern that may
  not match, and a value that does not match is dropped. In every other method
  but `walk_match`, below, a closure's parameter must always match, as in Rust.
- **`walk_match`** is our own, and walks a recursive value, such as a tree of questions: its closure takes a node to the
  array of its children, and the iterator gives each value of the input and then everything that the closure finds under
  it, as `#values.walk_match(|Question { yes, no, .. }| [yes, no])` does. The order is pre-order and depth first, and
  the closure is run on a node only when the walk goes on past it. As in `filter_match`, the parameter is a pattern that
  may not match, and a node that does not match has no children, so the leaves need no arm of their own; a plain name
  always matches, and the closure then deals with the leaves itself. A missing field is not read as "no children": `|n|
  [n.yes, n.no]` is an error at an `Answer`. The children are of the type of the node. A typed query with a known type
  checks this after the input is validated and before the query evaluates any value; with no known type nothing checks
  it, and a child of another type is walked like any other. An array is walked with `iter()`. A walk may visit at most
  `--walk-factor` times the number of nodes of the input value that it started from, which is 2 if the option is not
  given, and every value, part of a value and constructor is a node, including, in a typed query, the default of an
  part that is left out of a constructor, and the value of a const in place of its name. The children that wait to be
  visited may not have more nodes than that between them either, and all the children of a value are made and counted
  before any of them is yielded, so a later child that is too large, or that fails, stops `take` or `find` before it
  receives an earlier valid one. This stops a closure that doubles a value at each step, such as `|n| [{ a: n, b: n }]`,
  and one that leaves a copy waiting at every level, such as `|n| [n, n]`. Going past either is an error at that value,
  which says what to raise: `--walk-factor=N`, a whole number of at least 1. A closure that picks out distinct parts of
  its node stays within the factor 1, so the limits are only reached by a closure that makes new values or gives the
  same value more than once. Overlapping selections count as the second case:
  for `A { x: B { x: C } }`, returning `[B, C]` for `A` and `[C]` for `B` visits `C` twice, which is 4 values against 3
  nodes.
- **Values.** `v.x` is a field of a record, bare or as a constructor's body, or
  a named argument of a tuple. `v.0` is an argument by position. `v[i]` is an
  element of an array, and an error when out of range. Arrays have `len`,
  `is_empty`, `first`, `last` and `get(i)`, which give an `Option`, and `iter`,
  as an array is not an iterator. Options have `is_some`, `is_none` and
  `unwrap_or`.
- **Strings** have `char_count` (the code points) and `byte_len` (the bytes of UTF-8), `is_empty`, `contains`,
  `starts_with`, `ends_with`, `trim`, `to_lowercase`, `to_uppercase`, `split`,
  and `char_strings`, which gives the characters as strings, since Constructo
  has no character type yet. `chars` is reserved for that type. `+` joins
  strings. A string has no `len`, since it could mean either count, and `s.len()` is an error that names the two:
  `Strings have no len(); use char_count() for characters or byte_len() for bytes`. Where the query itself shows
  that the receiver is a string, as in `"abc".len()`, it is reported before any input is read. Where the types show it,
  it is reported before the query runs on any value, which is after the inputs have been read. Otherwise it is
  reported as the value arrives. Arrays keep `len`. A character here is a code point, not a grapheme cluster, whose
  boundaries change between versions of Unicode.
- **Records and constructors** are written as values are: `{ x: 1, y: 2 }`,
  `Point { x: 1, y: 2 }`, `Write("hi")`, `Users[u1, u2]`. A bare record names
  its fields; field shorthand, `Point { x, y }`, is allowed only after a
  constructor name, as in Rust. Struct update keeps the rest: `Config { port:
  8080, ..c }`, `{ b: 3, ..r }`.
- **`update`** is copy and assign: `c.update(|c| c.server.tls.port = 443)` is
  `c` with one place changed. The place is
  anything that the access syntax reaches from the parameter. `+=` and the other
  compound assignments follow the rules for arithmetic. Several changes chain:
  `c.update(|c| c.a = 1).update(|c| c.b = 2)`. A field is never deleted.
- **`if`** has an outfix form, `if c then a elseif d then b else e endif`, and
  Rust's form, `if c { a } else if d { b } else { e }`. `else` is required. In
  the outfix form every brace is a record.
- **`match`** has an outfix form, `match v with ARMS endmatch`, and Rust's form,
  `match v { ARMS }`. An arm is `pattern => expression`, with an optional `if`
  guard, separated by commas. Patterns have `_`, bindings, `name @ p`, `p | q`,
  literals, constructors with bodies and `..`, records and arrays. The `..` that
  ends an array, bare or as a constructor's body, may bind the rest as an array,
  as a slice pattern does in Rust: `[first, rest @ ..]`. `matches!(v, pattern)`
  is a Bool.
- **Operators** are Rust's, with Rust's precedence, and the additions that are marked in [the table](#operators).
  `&&`, `||` and `!` need Bools: there is no truthiness.
  `and` and `or` are the words of `&&` and `||`, with the same meaning and precedence, and `not(e)` is `!(e)`. `not` is
  a function and not a prefix operator, so `not a == b` is an error and `not(a == b)` shows what it covers. The three
  words are reserved nowhere: a field or a variable can still be called `not`, `and` or `or`, since each is read as an
  operator only where an operator is expected, or where `not` is followed by a parenthesis. `==`
  compares whole values; `<` and the others compare numbers, strings, and dates
  and times.
- **Strings** are written as in data, [raw or not](type-checking.md#strings), so `r"\d+"` is the string `\d+`.
- **Equality of constructors.** Where the types are known, `==`, `!=` and `in`
  compare the parameters of a tuple constructor, so that `P()`, `P(0)` and
  `P(x: 0)` are equal if `0` is the default of `x`. Without the types, the
  arguments are compared as they are written.
- **Membership and ranges.** `x in xs` asks whether `x` is in an array, by `==`, or in a range, and `xs.contains(x)`
  says the same. `in` is a comparison, so it has their precedence and does not chain. Its negation is `not(x in xs)`, as
  there is no `not in`. A range is written `a..b`, which stops before `b`, or `a..=b`, which includes it, and its
  ends are arithmetic, as in `x in 0..n + 1`. For `in`, a range is two comparisons and builds nothing, so it works for
  anything that `<` works on, which is numbers, strings, and dates and times, including `Float`s. A range is not
  a value that a query can keep, and it is not an iterator, as an array is not: it is written on the right of `in`,
  or with `.contains(x)`, or with `.iter()` for the elements of a range of whole numbers, as in
  `(0..4).iter().map(|n| n * n)`. A range of `Float`s cannot be iterated. A string is not a set, since `in` is not
  a substring test: `s.contains(t)` on strings still is one, and `n in "abc"` is an error.
- **Matching.** `s =~ full r` asks whether the string `s` matches the regex `r`. The word after `=~` says how much of
  the string has to match: `full`, all of it; `substring`, some part; `prefix`, a part at its start; `suffix`, a part
  at its end. There is no `=~` without one of them, and the words are not reserved anywhere else. The right side is
  any expression that gives a `Regex`, such as a literal, a field or a const. A `String` there is an error, since it
  has not been checked as a pattern. `=~` is a comparison, so it has their precedence and does not chain, and its
  negation is `not(s =~ full r)`.
- **Regexes** are written as in data, `Regex@"…"` or `⫽…⫽`, in expressions and in patterns. `==`, `!=` and `in`
  compare them by the text of the pattern. They have no order, so `<` and ranges refuse them.
- **Braces** are never blocks. It is always possible to write a query in which
  braces only denote records.

### Operators

From the loosest binding to the tightest. Those on one row bind alike, and parentheses group as usual.

| Operators                                                    | Meaning                        | Grouping         |
|--------------------------------------------------------------|--------------------------------|------------------|
| `=`, `+=`, `-=`, `*=`, `/=`, `%=`                            | assignment, only in `update`   | one, no chaining |
| `\|\|`, `or`\*                                                | or                             | left to right    |
| `&&`, `and`\*                                                | and                            | left to right    |
| `==`, `!=`, `<`, `<=`, `>`, `>=`, `in`\*, `=~ full`\* etc.    | comparison, membership, match  | no chaining      |
| `..`, `..=`                                                  | range                          | no chaining      |
| `+`, `-`                                                     | add (or join strings), subtract | left to right   |
| `*`, `/`, `%`                                                | multiply, divide, remainder    | left to right    |
| `as Nat`, `as Int`, `as Float`                               | cast                           | left to right    |
| `!`, `-`                                                     | not, negate                    | before operand   |
| `.field`, `.0`, `[i]`, `.method(...)`, `not(...)`\*          | access, call                   | left to right    |

An asterisk marks what Rust does not have. `=~` is always followed by `full`, `substring`, `prefix` or `suffix`. A range
is Rust's, but stands only on the right of `in` or, in parentheses, before `.contains(...)` or `.iter()`.

### Numbers

- The operands of arithmetic and of a comparison must be numbers of one kind,
  since each operator has a version for `Nat`, `Int` and `Float`. A literal
  adapts to the kind it meets, so `m.count + 1` and `m.y > 0.0` work, but values
  do not: a `Nat` compared with a `Float` needs `as Float`.
- A literal inside a value adapts only if its place there asks for a wider kind,
  as a field that is declared as a `Float` does, or a `Float` beside it in an
  array. `Some(...)` asks for nothing, so `Some(1)` is an `Option<Nat>`, and
  comparing it with an `Option<Float>` is an error: write `Some(1.0)`. In the same
  way `[1, 2]` is a `[Nat]`, so with a `Float` `f`, `f in [1, 2]` is an error. The
  reasons are in [decision 73][literals].
- `as` to the same kind does nothing. A narrowing cast that would change the
  number, such as `-1 as Nat` or `1.5 as Int`, is an error; one that would not,
  such as `5.0 as Nat`, is allowed. `as Float` adds `.0` to a whole number,
  without a `+`, and never changes its value, however large it is.
- `Nat` and `Int` are unbounded. A `Nat` below zero is an error. `/` truncates,
  `%` is the remainder, and division by zero is an error. `Float` arithmetic is
  `f64`, and a number too large for one is an error there.
- Comparison is exact on the text of the numbers, so `1.50 == 1.5`.
- A new `Nat` is plain digits, a new `Int` always has a sign, and a new `Float`
  from arithmetic is the shortest text that reads back as the same `f64`, always
  with a `.`. A value that is not changed keeps its text.

### Dates and times

The four types are those of
[decision 63](../decisions/0063-there-are-four-date-and-time-types.md).

- **Literals.** `Date@"2026-12-03"` and the others are written in a query and in
  a pattern with the same rules as in data, so
  `match d { Date@"2026-12-25" => ..., _ => ... }` works.
- **Comparison.** `==`, `!=`, `<`, `<=`, `>` and `>=` work between two values of
  the same kind, by value. An `OffsetDateTime` compares by its instant, so
  `OffsetDateTime@"2026-12-03T14:30+01:00" == OffsetDateTime@"2026-12-03T13:30Z"`
  is true. Two kinds are an error, as a `Nat` and a `Float` are: `< is given a
  Date and a DateTime, which have no common type`. Where the types are known, it
  is refused before the query runs, and so is a comparison of a date or time
  with any number, such as `e.on == 1`, even one whose kind is left open.
- **Parts** are methods, since a date is not a record and cannot be `update`d
  part by part: `year()`, `month()` and `day()` on the kinds with a date;
  `hour()`, `minute()`, `second()` and `nanosecond()` on the kinds with a time,
  all `Nat`; `date()` and `time()`, which take a `DateTime` or an
  `OffsetDateTime` apart; and `offset_minutes()`, an `Int`, on an
  `OffsetDateTime`. A method that a kind does not have is an error, `A Date has
  no method hour`.
- **Arithmetic** is by methods that each take an `Int` or a `Nat`, where a
  negative one subtracts: `add_years`, `add_months`, `add_weeks`, `add_days`,
  `add_hours`, `add_minutes`, `add_seconds` and `add_nanoseconds`. A `Date` has
  years to days, a `TimeOfDay` hours to nanoseconds, and a `DateTime` and an
  `OffsetDateTime` all of them. A `Nat` is accepted however it was obtained,
  such as from `len()`, since it becomes an `Int` without loss.
  - Months and years clamp to the end of the month, as chrono and jiff do:
    `Date@"2026-01-31".add_months(1)` is `Date@"2026-02-28"`, and a year after
    Feb 29 is Feb 28. So `add_months(1).add_months(-1)` does not always come back
    to where it started.
  - Arithmetic on an `OffsetDateTime` works on its local fields, the ones that
    are written, and keeps the offset, so `add_months` clamps to the month ends
    of the local date, and a day is always 24 hours.
  - A `TimeOfDay` wraps round midnight: `TimeOfDay@"23:00".add_hours(2)` is
    `TimeOfDay@"01:00:00"`.
  - A result outside the years 0000 to 9999 is an error at that value: `The
    result of add_days is outside the years 0000 to 9999`.
- **Differences.** `days_since(other)` on a `Date`, and `seconds_since(other)`
  on a `DateTime` or an `OffsetDateTime`, are `Int`s, between two values of the
  same kind. An `OffsetDateTime` uses its instant. A part of a second is
  truncated toward zero, so `a.seconds_since(b)` is always the negative of
  `b.seconds_since(a)`.
- **New values** are written in the canonical form, as the generated code
  writes them: `T` and `Z` in upper case, the seconds always written, and a
  fraction with the fewest digits that are exact. A value that is not changed
  keeps its text, as a number does.

### Types

Untyped means only that there are no types: the expression is still
type-checked. What the expression fixes is checked before any value is read, so
`if v.ok then 1 else "failed" endif` is refused. What comes from the data is
checked as each value arrives, by its kind, and a mismatch is an error at that
value. Without the types, constructor names match by their exact text, a named
argument that is not written by name, a const, and a field or argument that is
left to its default cannot be known, and asking for one is an error that says to
supply the types. So `s.port` on `Server { host: "a" }` is `This Server does not
give port, and without the types it cannot be known whether it is left to its
default`.

Typed, a named argument is found however it was written, a field or argument
that is left out takes its default, a const is seen into, a number takes the
kind of its place, so a `5` in a `Float` field is a `Float`, and the constructor names of the query are
resolved as a values file of the root project would resolve them, so an unknown
one is an error. An array that the query makes, with `[...]` or `collect`, has
the join of the types of its elements, as the types give `[1, 2.5]` the type
`[Float]`, so collecting an `[Int]` and a `[Float]` makes a `[[Float]]`.
`update` checks that the new value fits, by its type as well as its value, so
`const h: Float = 5` does not fit a `Nat` field, and a field or argument that was
left out and that it changes is written by name.

A typed query may also name a const of the types in an expression, as `origin`
or `shapes::origin`: a name that no pattern binds is a const, and a binding
hides a const of the same name, so `#values.map(|origin| origin)` gives each
value. A name that is neither is an error, `oops is not bound by any pattern,
nor a const of the types`. A pattern never compares with a const: a lower-case
name in a pattern always binds, so that a pattern means the same typed and
untyped, and a const is compared in a guard, `match p { q if q == origin => ...,
_ => ... }`. Untyped, a name that no pattern binds is an error that says to
supply the types. `true`, `false` and `null` are values of the query in both.

A constructor that a typed query builds a value with must be used as it is
declared, with `--type` or without: in the form that it has, with every field
or argument that is not [optional](type-checking.md#optional-parts) and no
unknown one, and each of its type. So for
`enum Box = Box { w: Float, h: Float };`, `Box { w: 3.0 }` is refused with
`Missing field h in Box`, and `Box { w: 3.0, h: "x" }` with `The field h of Box
is given a String, which does not fit its type, Float`. A record with a `..base`
takes the fields that it does not give from the base, which must be a value of
the same constructor. This is checked before the query runs, except for what is
not known until a value arrives, such as the type of a part without `--type`,
which is checked when the constructor is built. The same holds in a `where`.

The parts of a generic constructor must agree about its type parameters, as in
`check`. So for `enum Pair<T> = Pair(T, other: T);`, `Pair(1, "a")` is refused
with `The argument other of Pair is given a String, which does not fit its type,
Nat`, and so is `Pair(1, p.name)` where the `name` is a `String`: before the query
runs if `--type` shows it, and otherwise when the constructor is built.

- **Numbers agree,** and take the widest of their kinds, so `Pair(1, 2.5)` is a
  `Pair<Float>`, and its first part is a `Float` to the rest of the query. This
  does not depend on `--no-widening`, which is about the inputs.
- **What nothing fixes agrees with anything,** as the `T` of `None` or the
  elements of `[]`, so `Pair(None, Some(1))` is a `Pair<Option<Nat>>`.
- **A `..base` counts with its own type** for the fields that it supplies. So
  `Cons { head: "a", ..c }`, where `c` is a `List<Nat>`, is refused even if the
  `tail` of `c` is `Nil`, while `Box { of: "a", ..b }` takes nothing from `b` and is
  a `Box<String>`.
- **The elements of an array** agree in the same way, in `[...]` and in `collect`,
  so `[Some(1), Some("a")]` and an array of values of two enums are refused.
- **`update` keeps the type of the value,** also of one that the query made, so
  `Pair(1, 2).update(|p| p.other = 2.5)` is refused. What was open is fixed by the
  new value: after `Pair(None, None).update(|p| p.0 = Some(1))`, only an
  `Option<Nat>` can go in the other part.

A query is only accepted if its types were checked to the full. Where the answer
depends on the type of a value from the data that is too large to work out, with more
nodes than `--infer-limit` or 10,000 if that is more, the query stops with an error that
starts with `Cannot tell whether`:

- **The parts of a value,** as in `Cannot tell whether the parts of Pair agree with each
  other`. That includes a value beside itself, as in `[v, v]`, so the answer does not
  depend on the order of the parts.
- **The new value of an `update`,** and a part of a constructor, which may not be of the
  type of their place.
- **The kind of a number,** as the `1` of `[1, 2.5]` is a `Float`, so that `/ 2` gives
  `0.5`. Without the type it cannot be told from a `Nat`, so it cannot be used in
  arithmetic, compared, or used as an index. It can be cast, as in `v.n as Float`.

What does not depend on the type is not stopped, such as a field that is only written
out, and nor is a `where`. With `--type` the type is given and need not be worked out.

With `--type`, more is checked before the query runs on any value: a field or
parameter that no constructor of the type has, a pattern whose constructor is of
another type, a new value that cannot fit where `update` puts it, and a `match`
that does not cover every constructor of its enum. The operands of operators, the
arguments of methods, conditions, guards, indexes and literal patterns must fit
the types. The branches of an `if`, the arms of a `match` and the elements of an
array must have a common type, whichever of them would be taken. A written number
that is a branch adapts to the others, but numbers inside the branches must be of
one kind, so `[v.n]` and `[v.f]` are not branches of one `if` where `n` is a `Nat`
and `f` a `Float`.

Checked and unchecked processing give the same result whenever both succeed,
given types that agree with the distinctions that the text shows; either may
fail where the other succeeds.

## Output

If the result is an iterator, each item is written as a value, as it is made;
otherwise the one result is written. A value is written as `convert --from`
writes values: on one line if that is at most 80 characters wide, and spread
over lines otherwise, or all on one line with `--compact`, or `-c`. Typed, a name is
written as the project of the source of its value writes it, and a name that the
query makes as a values file of the root project would write it: bare, else
through a group, else in full, as `convert --from=json-typed` writes a name.

### Output for other programs

Two options suit the output to tools such as `grep`, `sed` and `xargs`. They are independent of each other, so that
`-0` alone keeps the written form of the values. The design is [decision 71][raw].

[literals]: ../decisions/0073-a-literal-widens-only-where-its-place-asks-for-it.md
[raw]: ../decisions/0071-query-has-independent-options-for-raw-output-and-nul-endings.md

- **`-r`, `--raw-output`** writes no `;` after a result. A result that is itself a string, a date, a time or a regex is
  also written as its bare text, with no quotes, escapes or type name: a string as its characters, a date or a time as
  its text, and a regex as its pattern. The text of a date or a time is as [above](#dates-and-times): as it was spelt
  if it is unchanged from the input, so `TimeOfDay@"23:00"` is written `23:00`, and in the canonical form if the query
  made it, so `.add_hours(0)` on it gives `23:00:00`. A string inside an array, a record or a constructor keeps its
  quotes, and so does the one in `Some("a")`, for which `.unwrap_or("")` gives the string.
- **`-0`, `--output0`** ends each result with a NUL character in place of the new line. The last result has one too.

| Options | The result `"a"` is written as |
|---------|--------------------------------|
| none    | `"a";` and a new line          |
| `-r`    | `a` and a new line             |
| `-0`    | `"a";` and NUL                 |
| `-r0`   | `a` and NUL                    |

Neither option changes the layout, so a large array or record is still spread over lines, unless `--compact` is given.
A newline in a bare string is written as it is, and `-r0` keeps such results apart:

```text
constructo query -r0 -e '#values.map(|p| p.name)' people.values | xargs -0 -n1 echo
```

A bare text that holds U+0000 cannot be written with `-r0`, since it would be read as two results, and is an error.
Without `-r` the character is written as the escape `\u0000`, and under `-r` alone it is written as it is, as a new line
is.

## Errors and exit codes

A diagnostic is written as `ERROR: <message> (<file>, line L, col C)`. A mistake
in the query is in `<query>`, at its position in the expression. An error at a
value is at the place where the value was written: in an input file for a part
of the input, even inside an array, record or constructor that the query built,
as the children that a `walk_match` closure gives often are, and in `<query>`
for a value that the query made.

- **Exit code 0:** the query ran to the end. No output is not an error.
- **Exit code 1:** an error in the inputs: a syntax error, a types file among
  the values of an untyped query, and, typed, the errors of `check`; and an
  error at a value as the query runs, such as a missing field, an index out of
  range, a number of the wrong kind, a `Nat` below zero, a value that no arm of
  a `match` matches, or branches whose types depend on the values and have no
  common type. The values before an error at a value have been written; typed,
  an error in the inputs is found before anything is written. A `walk_match` that passes its limit is an error at the
  value that it started from. Under `-r0`, a result that is written as bare text and holds U+0000 is an error,
  written as `ERROR: A result holds U+0000, which --raw-output cannot write with --output0`, with no position. A
  string inside an array, a record or a constructor is written with the escape `\u0000`, so it is not an error.
- **Exit code 2:** a mistake in the query. A syntax error, a name that no
  pattern binds, a closure's parameter that may not match and branches with no
  common type, when the query fixes their types, are found before any input is
  read. Typed, an unknown constructor, a `--type` that is not a type, and what
  `--type` lets the types find are found once the inputs have been read and
  checked, before the query runs on any value. Also an option or an argument
  that is not understood, an option for the types in an untyped query, an input
  that cannot be read, and an output that cannot be written, as for `convert`.

See [the exit codes](exit-codes.md).
