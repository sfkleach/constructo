# The convert command

`constructo convert` reads data-values and writes them in another notation. This document says what it reads, what it
writes, what it prints when something is wrong, and what its exit code means. Five formats exist so far: `json-exact`,
which writes every kind of value in an explicit form and needs no types, `jsonl-exact`, which writes the same encoding
on a line for each value, `json-typed`, which writes natural JSON in the shapes that serde uses, and needs the types,
`jsonl-typed`, which writes the same encoding on a line for each value, and `xml`, which writes the explicit form of
`json-exact` as XML. With `--from` all five are read back and the values are written as text. The typed ones need the
type that the JSON is a value of, which `--type` gives.

```text
constructo convert --to=json-exact|jsonl-exact [--to-array] [-c|--compact] [-x] [--stdin] [FILES]...
constructo convert --to=xml [-c|--compact] [-x] [--stdin] [FILES]...
constructo convert --to=json-typed|jsonl-typed [--to-array] [-c|--compact] [--project=FOLDER] [OPTIONS] [FILES]...
constructo convert --from=json-exact|jsonl-exact|xml [-c|--compact] [--stdin] [FILES]...
constructo convert --from=json-typed|jsonl-typed --type=TYPE [-c|--compact] [--project=FOLDER] [OPTIONS] [FILES]...
```

Exactly one of `--to` and `--from` is given. `--to` writes JSON, and is what most of this document is about. `--from`
is the other direction, and has [its own section](#reading-back-with---from).

## Inputs

The inputs are the `FILES`, in the order that they are written, and then the standard input if `--stdin` is given,
which is processed as one more file, named `<stdin>`, after the others. A run needs at least one of them, and without
one the command line is refused as a usage error (exit code 2).

For `json-exact`, `jsonl-exact` and `xml` an input is read as a values file. For `json-typed` and `jsonl-typed` the
inputs are those of [the check command](check-command.md), as [its section](#the-format-json-typed) says. The inputs are
read one at a time. An input that cannot be read ends the run at once with exit code 2. An input that has a syntax
error, or for `json-exact`, `jsonl-exact` and `xml` is a types file, ends the reading with exit code 1, so that an
unreadable input after it is never reached, as for [the check command](check-command.md). The standard input is only
read if none of the files has failed.

- **A types file** is an error, whatever its place: `NAME is a types file; convert reads values files`, at line 1,
  column 1 of the file. The kind of a file is decided by its first token, as the check command says.
- **A file with no declarations and no values**, which is empty or has only comments, is ignored. The parser takes such
  a file for a types file, but as it has nothing in it the kind makes no difference.
- **Values** in a file are separated by semi-colons, as they are everywhere. There are no types, so nothing is checked
  against a schema: `[1, "x"]` is converted as it is. A name is not looked up either. A name is a const or a constructor
  by its form alone, as [decision 35](../decisions/0035-a-const-name-starts-with-a-lower-case-letter.md) says.

For these formats the prelude is not loaded and no project is read, because nothing is resolved. Of the options of
the check command, only `-x` and `--no-experimental` are accepted, since the postfix `?` has to be switched on to be
parsed. A `?` is written as the `Some(...)` that it stands for. The options that `json-typed` takes in addition, such
as `--project` and `--no-prelude`, are refused: `ERROR: --no-prelude does not apply to json-exact, which needs no
types`, with exit code 2.

## One value, or all of them

This section is about `json-exact` and `json-typed`, which each write a single document. The lines formats write every
value, as [their sections](#the-format-jsonl-exact) say, and so does [`xml`](#the-format-xml), whose one document is a
list of all of them.

- **By default the first value is converted.** It is the first value that there is, across the inputs in order, so an
  input with no values is passed over. If any value follows it, in the same input or in a later one, there is one
  warning, at the position of the first value that follows: `More values follow; only the first was converted, so use
  --to-array for all`. Only the first of them is named, and the exit code is still 0.
- **With `--to-array` every value of every input is converted**, in order, and written as one JSON array. No values at
  all give `[]`. There is no warning.
- **Without `--to-array`, no value at all is an error**: `No value to convert`, at line 1, column 1 of the first input,
  with exit code 1.

Only the values that are converted are encoded, and for `json-typed` only they are type-checked. So a duplicate name in
a value that comes after the first one is not an error unless `--to-array` is given, and nor is a type error. Converting
the first value is a convenience, and it does not ask for the rest of the file to be right.

## Output

The output is written to the standard output. A format that writes one document, `json-exact`, `json-typed` and `xml`,
writes it only if the conversion is whole, since a document that was cut short by an error would not be valid, so an
error leaves the standard output empty. A lines format writes each line as it is converted, as [its
section](#the-format-jsonl-exact) says. Warnings and errors go to the standard error, in the usual form, which for a
warning starts `WARNING:`. See [the exit codes](exit-codes.md).

If the output cannot be written, as when it is a pipe whose reader has gone, the run ends with exit code 2. A reader
that has gone, as `head` does, is what the reader asked for, so there is no message for it, and for any other failure
the message is `ERROR: Cannot write the output: REASON`.

`--compact`, or `-c`, writes no white space at all: `{"nat":"5"}`. Without it the output is indented by two spaces,
with a space after each `:` and `,`, and it is laid out for reading. A container is written on one line if that line
is at most 80 characters wide. The width is that of the text of the container alone, so the indentation, the key
that it follows and a comma after it are not counted, and a container is laid out the same wherever it is. A
container that is wider is spread over lines, with one member on each, and each member is laid out by the same rule.
An empty container is always on one line. So `{"nat": "5"}` and `{"constructor": "Write", "tuple": [{"string":
"hi"}]}` are one line each, and a longer value is spread, with the parts of it that are narrow enough still on one
line:

```json
{
  "Config": {
    "name": "n",
    "on": false,
    "speed": "Slow",
    "tags": ["x"],
    "size": {"w": 2.0, "h": 1.0}
  }
}
```

There is no maximum column, since indentation can make a line as long as the nesting is deep. A string is never broken,
so a long one makes a long line. The width is in characters, with each escape counted as the characters that it is
written with. The layout depends on how long the text of a value is, so a change to a string can change the lines of
the value that holds it.

The output ends with a new line in both layouts. Strings are written with the escapes of RFC 8259: the quote, the
backslash and the control characters are escaped, and everything else, including what is not ASCII, is written as it is.

## The format `json-exact`

Every value is a JSON object that says what kind of value it is, so that its kind, its structure and the text of its
numbers are kept, and it can be read back as the same value. What is not kept is the text of the file around the
values: comments, layout, and the spelling of a string, since `"a"`, `"\u0061"` and `r"a"` are the same string.

| A value             | Is written as                                                                      |
|---------------------|------------------------------------------------------------------------------------|
| `5`                 | `{"nat": "5"}`                                                                     |
| `+5`, `-7`          | `{"int": "+5"}`, `{"int": "-7"}`                                                   |
| `1.50`              | `{"float": "1.50"}`                                                                |
| `"hi"`              | `{"string": "hi"}`                                                                 |
| `Date@"2026-12-03"` | `{"date": "2026-12-03"}`                                                           |
| `⫽a+⫽`              | `{"regex": "a+"}`                                                                  |
| `TimeOfDay@"14:30"` | `{"time_of_day": "14:30"}`                                                         |
| `[1, 2]`            | `{"array": [{"nat": "1"}, {"nat": "2"}]}`                                          |
| `{ b: 1, a: 2 }`    | `{"record": {"b": {"nat": "1"}, "a": {"nat": "2"}}}`                               |
| `red`               | `{"const": "red"}`                                                                 |
| `Quit`              | `{"constructor": "Quit"}`                                                          |
| `Move { x: 1 }`     | `{"constructor": "Move", "record": {"x": {"nat": "1"}}}`                           |
| `Write("hi")`       | `{"constructor": "Write", "tuple": [{"string": "hi"}]}`                            |
| `Span(1, end: 3)`   | `{"constructor": "Span", "tuple": [{"nat": "1"}], "named": {"end": {"nat": "3"}}}` |
| `Users[u1, Bob]`    | `{"constructor": "Users", "array": [{"const": "u1"}, {"constructor": "Bob"}]}`     |

(The examples are shown on one line each. Pretty output spreads those that are wider than 80 characters, as above.)

- **Numbers keep their text.** The number is a string, exactly as it was written, so `+5` keeps its plus, `1.50` its
  trailing zero and `-2.5e3` its exponent. A number is never made into a JSON number, so that none can be rounded.
- **A string** is the decoded string, with its escapes resolved and then escaped again for JSON.
- **A date or a time keeps its text,** as a number does: the decoded content of its string, exactly as it was written,
  with a lower-case `t` or a missing `:SS` kept, so that it is read back as the same value. The keys are `date`,
  `time_of_day`, `date_time` and `offset_date_time`.
- **A regex** is its pattern, under the key `regex`, however it was written, and so it is read back as
  `Regex@r"a+"` even if it was `⫽a+⫽`. In `json-typed` it is a string, and in `xml` the element `regex`. A pattern is
  checked when it is read back, from any of them.
- **A name** is kept as it was written, and a qualifier is part of it: `shapes::Circle` and `a.b::red`. A name is a
  `constructor` if the last part of it starts with a capital letter, and a `const` if it starts with a lower-case letter
  or `_`. A const has no body.
- **The members of a record** keep the order in which they were written, and so do the named arguments.
- **A constructor** has the key `constructor` and then at most one key for its body, `record`, `tuple` or `array`. An
  empty body is kept: `Ping()` is `"tuple": []`, `Move {}` is `"record": {}` and `Users[]` is `"array": []`, and none
  of them is the same as no body at all.
- **A tuple** has the positional arguments in `tuple`, and the named ones, if there are any, in `named` after it. The
  grammar puts the positional arguments first.
- **The keys** of a constructor are always in the order `constructor`, its body, `named`.

### Errors of the encoding

A JSON object cannot hold a name twice. A record, a record of a constructor, or the named arguments of a tuple that
gives a name twice is an error at the second, and the conversion stops. The messages are those of the type check:
`Duplicate field a`, and `Argument a is given more than once in NAME`.

## The format `jsonl-exact`

`--to=jsonl-exact` writes each value of each input, in order, as the `json-exact` encoding of it on one line, with no
white space in it, and a new line at the end of each line. So a line is exactly what `--compact` gives for a value, and
the lines are the elements of the array that `--to-array` gives for `json-exact`.

- **Every value is converted**, so there is no first value to choose and no warning for the ones that follow.
- **No values at all give no output**, and the exit code is 0. The lines of nothing are nothing, and an empty array
  would not be a line.
- **`--compact` makes no difference**, since a line has no layout. It is accepted.
- **`--to-array` is a usage error**, exit code 2: `ERROR: --to-array does not apply to jsonl-exact, which writes each
  value on a line of its own`. An array is how one document holds many values, and a lines format has no such thing, so
  asking for both is refused and not ignored.
- **The lines are streamed.** Each is written as soon as its value is converted, so a large input does not have to be
  held as output, and a program that reads the lines can start before the conversion is over.
- **The errors are those of `json-exact`**, and the conversion stops at the first. Every input is read before any value
  is converted, so an error in the syntax of any of them, or a types file, leaves the standard output empty. An error in
  a value, such as a name given twice, comes when the value is reached, and the lines before it have been written. Every
  line that is written is complete, and the error is reported on the standard error with exit code 1.

## The format `json-typed`

`--to=json-typed` writes natural JSON, in the shapes that serde writes for the Rust types that the declarations would
be, so that a program that reads such JSON can read it. What a value is written as depends on its type, which is why the
types are needed. They decide whether `5` is `5` or `5.0`, what an omitted part is, and which names are `Bool` and
`Option`. See [decision 37](../decisions/0037-typed-json-follows-serde.md).

### Inputs and checking

The inputs are those of the check command, in the same order: the types files of the project named by
`--project=FOLDER`, then the `FILES`, then the standard input if `--stdin` is given. The `FILES` and the standard input
may hold types files as well as values files, told apart by the first token, and every types file must come before every
values file. Only the values files give values. The prelude is loaded unless `--no-prelude` is given, and `Bool` and
`Option` are those of the prelude.

The types are checked as the check command checks them: syntax, names, and the validity checks. Then the values that are
converted are type-checked, and any error is reported as the check command reports it, with exit code 1 and nothing on
the standard output. The run stops at the first type error. A value that fails a
[`where` clause](type-checking.md#where-clauses) is such an error, and there is no option to skip the validation. The
formats that need no types, `json-exact`, `jsonl-exact` and `xml`, validate nothing. The first value, the warning,
`--to-array`, the layout and `--compact` are as for `json-exact`.

### The options

| Option                            | Meaning                                                  |
|-----------------------------------|----------------------------------------------------------|
| `--project=FOLDER`                | The project whose types files come first.                |
| `--prelude`, `--no-prelude`       | Whether the prelude is loaded.                           |
| `--widening`, `--no-widening`     | Whether a `Nat` fits where an `Int` or `Float` is.       |
| `--allow-refs`, `--no-allow-refs` | Whether the value of a const may name another const.     |
| `--infer-limit=N`                 | The most nodes that the type of a const may have.        |
| `--default-limit=N`               | The most nodes that the default of an omitted part has.  |
| `--dev`, `--no-dev`               | Whether imported folders are left out of the lock check. |
| `-x`, `--no-experimental`         | The experimental features of the syntax.                 |

They mean what they mean for [the check command](check-command.md), and the keys of `[check]` of a settings file with
the same names, `prelude`, `widening`, `allow-refs`, `infer-limit`, `default-limit` and `dev`, set them. The values are
always type-checked, and the run stops at the first error, so `--no-type-check` and `--continue` are not accepted, and
nor are `--verbose` and `--print-config`. A project that imports a folder needs its lock, unless `--dev` is given, as
for the check command.

### The mapping

| A value                                   | Is written as                           |
|-------------------------------------------|-----------------------------------------|
| `5`, `+5`, `-5`, `1.50`                   | `5`, `5`, `-5`, `1.50`                  |
| `"hi"`                                    | `"hi"`                                  |
| `Date@"2026-12-03"`                       | `"2026-12-03"`                          |
| `⫽a+⫽`                                    | `"a+"`                                  |
| `TimeOfDay@"14:30"`                       | `"14:30:00"`                            |
| `OffsetDateTime@"2026-12-03t14:30+01:00"` | `"2026-12-03T14:30:00+01:00"`           |
| `[1, 2]`                                  | `[1, 2]`                                |
| an untagged record `{ b: 1, a: "x" }`     | `{"b": 1, "a": "x"}`                    |
| `Bool`: `true`, `False`                   | `true`, `false`                         |
| `Option`: `None`, `null`                  | `null`                                  |
| `Option`: `Some(1)`                       | `1`                                     |
| a const reference `five`                  | the value of the const, written as here |
| a bare constructor `Dot`                  | `"Dot"`                                 |
| a record constructor `Circle { r: 1.0 }`  | `{"Circle": {"r": 1.0}}`                |
| a tuple constructor `Pair(1, 2)`          | `{"Pair": [1, 2]}`                      |
| a tuple with one parameter `Wrapper(5)`   | `{"Wrapper": 5}`                        |
| a tuple with none, `Ping()`               | `{"Ping": []}`                          |
| an array constructor `Items[1, 2]`        | `{"Items": [1, 2]}`                     |

- **Names.** The name of a constructor is the one that its enum declares, whatever project it is in and however the
  importing project has hidden or renamed it. `lib::Circle` from the project `com.example.lib` is `"Circle"`.
- **Enums.** A constructor with no body is a string, and any other is an object with the name for its one key. So an
  enum of bare constructors is a string, as in `"Fast"`, and a bare constructor of an enum that has others with fields,
  such as `Dot`, is a string too.
- **Tuples.** The arguments are written in the order of the parameters, with no names, and an argument that was left out
  is written as its default. A tuple with one parameter is written as that value alone, as serde writes a newtype
  variant, and one with none is `[]`.
- **Records.** The fields are written in the order of the declaration, wherever they were written. An untagged record
  has the type that its value gives it, so it keeps the order that it was written in, and a field of the type
  `{ w: Float, h: Float }` has the order of that type. An optional field of a constructor that was left out is written
  as its default, in its place in the declaration.
- **Numbers.** A number is written as the text that it was written as, so that one of any size is exact, and what a
  reader can hold is the reader's limit. A `+` is dropped and so are the zeros in front of the whole part, since JSON
  allows neither (`+5` is `5` and `007` is `7`). A number in a `Float` slot that has no point or exponent gets `.0`, so
  `1` where a `Float` is expected is `1.0`, and a typed reader sees a float. The slot is the type that the value has
  when the whole of it has been checked, so in `[1, 2.5]` both are floats.
- **Dates and times.** A date or a time is a JSON string in the canonical form, which is the RFC 3339 string that serde
  writes for the types of chrono, time and jiff: `T` and `Z` in upper case, the seconds always written, a fraction with
  the fewest digits that are exact and none if it is zero, and an offset of zero written `Z`.
- **Bool and Option.** They are told by the project that declares them, and not by their names, so an enum of your own
  that is called `Bool` is an ordinary enum, and so are both of them under `--no-prelude`. `Some(x)` is written as `x`,
  and `None` and `null` as `null`.
- **`Some(None)`.** An `Option` inside an `Option` is written as the one that is inside, and `Some(None)` would be read
  back as `None`, so it is an error: `Some(None) cannot be written as JSON, since it would read back as None`, at the
  value, with exit code 1. `Some(null)` is the same, since `null` is `None`.
- **Omitted parts.** Only a field or parameter that is [marked as optional](type-checking.md#optional-parts) can be left
  out. The default of a type is the zero of a number (`0`, `0`, `0.0`), the empty string, midnight
  for a `TimeOfDay` (`"00:00:00"`), the empty array, the record of the defaults of the fields, and the first
  constructor of an enum with the defaults of its fields, as
  [decision 18](../decisions/0018-an-omitted-named-argument-takes-the-default-of-its-type.md) says. For `Bool` that is
  `false`, for `Option` it is `null`, and a one-parameter tuple is written as its one value.
- **Consts.** A reference to a const is replaced by its value, which is checked again against the type that the
  reference has, so that it is written for that type. `five`, where `const five = 5;`, is `5` on its own and `5.0` where
  a `Float` is expected. Each reference to a generic const is written for its own type.

### Errors of the encoding

Besides the errors of the check, the encoding refuses a value that is nested more than 300 levels deep, counting the
consts that it refers to: `The value is nested too deeply to convert`. A chain of consts is as deep as it is long, so a
very long one is refused and not followed. It also refuses a value of more than 1,000,000 nodes in all, counting
every reference to a const as the whole of the value of the const, and the nodes of the default of every omitted
part as well: `The value is too large to convert`. Without this, a const that refers twice to another, and so on
for a few dozen levels, would be written out as billions of nodes, and so would a const that is used many times with an
omitted part whose default is large, though each default is under the limit of `--default-limit`.
Nothing else is an error: a value that has passed the check has a JSON form.

## The format `jsonl-typed`

`--to=jsonl-typed` writes each value of each input, in order, as the `json-typed` form of it on one line, with no white
space in it, and a new line at the end of each line. So a line is exactly what `--compact` gives for a value with
`json-typed`, and the lines are the elements of the array that `--to-array` gives. It behaves as `jsonl-exact` does,
with the inputs, the options, the settings and the checking of `json-typed`:

- **Every value is converted, and so every value is type-checked.** There is no first value to choose and no warning for
  the ones that follow.
- **The lines are streamed**, as for `jsonl-exact`. The types, and the syntax and the names of every input, are checked
  before the first value is converted, so an error in any of them leaves the standard output empty. After that the first
  error in a value, such as a type error or `Some(None)`, ends the run with exit code 1, and the lines before it have
  been written.
- **No values at all give no output**, and the exit code is 0, including where the inputs are only types files.
- **`--compact` makes no difference**, and is accepted. **`--to-array` is a usage error**, exit code 2, for the reason
  that it is for `jsonl-exact`.

## The format `xml`

`--to=xml` writes every value of every input, in order, as one XML document. It is exact in the sense of `json-exact`:
the kind of every value, its structure and the text of its numbers are kept, no types are needed, and what is not kept
is the text around the values, which is the comments, the layout and the spelling of the escapes in a string. See
[decision 40](../decisions/0040-xml-is-written-with-attributes-and-a-values-root.md).

The document starts with the declaration `<?xml version="1.0" encoding="UTF-8"?>`, and its root is `values`, which is
not a kind of value. The root holds the values, so a document is always a list, and there is no choice between one
value and an array. Every other element is empty or holds only elements, and the text of a literal or a name is an
attribute: `value` for a number, a string, a date or a time, and `name` for a name. A name is never made an element
name, since a qualified name such as `shapes::Circle` is not a valid XML name. A date or a time keeps its text, as in
`json-exact`, and its elements are `date`, `time-of-day`, `date-time` and `offset-date-time`.

| A value             | Is written as                                                                 |
|---------------------|-------------------------------------------------------------------------------|
| `5`                 | `<nat value="5"/>`                                                            |
| `+5`, `-7`          | `<int value="+5"/>`, `<int value="-7"/>`                                      |
| `1.50`              | `<float value="1.50"/>`                                                       |
| `"hi"`              | `<string value="hi"/>`                                                        |
| `Date@"2026-12-03"` | `<date value="2026-12-03"/>`                                                  |
| `⫽a+⫽`              | `<regex value="a+"/>`                                                         |
| `TimeOfDay@"14:30"` | `<time-of-day value="14:30"/>`                                                |
| `[1, 2]`            | `<array><nat value="1"/><nat value="2"/></array>`                             |
| `{ b: 1, a: 2 }`    | `<record><field name="b">...</field><field name="a">...</field></record>`     |
| `red`               | `<const name="red"/>`                                                         |
| `Quit`              | `<constructor name="Quit"/>`                                                  |
| `Move { x: 1 }`     | `<constructor name="Move"><record>...</record></constructor>`                 |
| `Write("hi")`       | `<constructor name="Write"><tuple><string value="hi"/></tuple></constructor>` |
| `Span(1, end: 3)`   | `<constructor name="Span"><tuple>...</tuple><named>...</named></constructor>` |
| `Users[u1, Bob]`    | `<constructor name="Users"><array>...</array></constructor>`                  |

(The examples are shown on one line each, and `...` stands for the elements inside.)

- **The correspondence with `json-exact` is one to one.** The kinds are the same. A record is a `record` of `field`
  elements, each with one value in it, and a constructor has at most one body, `record`, `tuple` or `array`, and then
  `named` after a `tuple`, which holds `field` elements. The members and the named arguments keep the order in which
  they were written.
- **An empty body is kept.** `Ping()` is `<constructor name="Ping"><tuple/></constructor>`, `Move {}` has `<record/>`
  and `Users[]` has `<array/>`, and none of them is the same as no body at all.
- **Numbers keep their text**, as written: `+5` keeps its plus, `1.50` its trailing zero and `-2.5e3` its exponent. A
  name is kept as written, with its qualifier, and is a `const` if the last part of it starts with a lower-case letter
  or `_` and a `constructor` otherwise.
- **An attribute is in double quotes.** `&`, `<`, `>` and `"` are written as `&amp;`, `&lt;`, `&gt;` and `&quot;`. A
  tab, a newline and a carriage return are always written as `&#9;`, `&#10;` and `&#13;`, since an XML parser reads one
  that is written as itself in an attribute as a space, and would change the string. Everything else is written as it
  is, in UTF-8, so the white space at the ends of a string is kept.
- **A string or a regex that XML 1.0 cannot hold is an error**, with exit code 1. XML 1.0 has no way to write the control
  characters U+0000 to U+001F other than tab, newline and carriage return, nor U+FFFE and U+FFFF, not even as a numeric
  reference. The error is at the literal and names the character: `The string holds U+0001, which XML 1.0 cannot
  write`, or `The regex holds` for a regex. XML 1.1 is not used, because it still cannot write U+0000 and many tools do not read it.
- **A name given twice is an error**, with the messages of `json-exact`, `Duplicate field a` and `Argument a is given
  more than once in NAME`, though XML could hold both. The two formats are kept to the same inputs.

The layout is one element on each line, with two spaces of indentation for each level and a new line at the end, and an
element with nothing in it is closed by `/>`. There is no rule about width, so what is written for a value never depends
on what is around it. `--compact` writes the declaration, a new line, and then the document on one line, with no white
space between the elements. For example, `Move { x: 1 }; red;` is written as:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<values>
  <constructor name="Move">
    <record>
      <field name="x">
        <nat value="1"/>
      </field>
    </record>
  </constructor>
  <const name="red"/>
</values>
```

- **Every value is converted**, so there is no first value to choose and no warning for the ones that follow.
- **No values at all give `<values/>`**, with exit code 0, since an empty list is a valid document and nothing is wrong
  with the inputs.
- **The document is written whole.** Every input is read and every value is encoded before anything is written, so an
  error anywhere, in the syntax, in a name or in a string, leaves the standard output empty.
- **`--to-array` is a usage error**, exit code 2: `ERROR: --to-array does not apply to xml, which always writes a list
  of values`.
- **The options** are those of `json-exact`: `--compact`, `-x`, `--no-experimental`, `--stdin`, `--config` and
  `--cache` are accepted, and the options for types are refused with `ERROR: --no-prelude does not apply to xml, which
  needs no types`.

## Reading back with `--from`

`--from` reads the JSON that `--to=json-exact` or `--to=jsonl-exact` writes, and writes the values as text, in the
syntax of data-values, to the standard output. `--to` and `--from` say which way the conversion goes and not which is
the input: in both cases the files are the inputs and the standard output is the output. The inputs are `FILES` and
then `--stdin`, as for `--to`. There is no option to name an output file, since the standard output can be redirected.

- **`--from=json-exact`** reads a JSON document in each input. An object is one value. An array is a list of values,
  which is what `--to-array` writes, and each element is read as a value. Anything else is an error. An array may be
  empty, and gives no values. A file with no JSON in it, empty or only white space, is an error: `Expected a JSON
  value`. That is unlike a file of data-values, which may be empty, because an empty file is not a JSON document.
- **`--from=jsonl-exact`** reads a value from each line, as `--to=jsonl-exact` writes them. A line that is empty or
  has only white space is skipped, and a line may end `\r\n`. Each other line is a JSON object. An array on a line is an
  error, since a line is one value. A file with no lines gives no values and is not an error. The positions in an error
  are those of the file, so a problem on line 5 says line 5.
- **The reading is strict.** An object has exactly the keys that `--to` writes and no others, in any order. A key that
  is repeated, missing or unknown is an error at that key, and so is a body that is not one of `record`, `tuple` and
  `array`, and `named` without a `tuple`. The members of a `record` and of `named` are kept in the order written. A
  number is a JSON string, and its text must read back as a literal of the kind that its key names, so `"+5"` is an
  `int` and is not a `nat`. A JSON number in its place is an error that says to write it as a string. The text of a
  date or a time must be valid for its key, or it is an error at the text: `Invalid Date`. A name has to be
  one that data-values can have, a const for `const` and a constructor for `constructor`, and a field name for the
  members. The lexer and parser of data-values decide all of this, and the reader holds no second grammar.
- **The JSON may be nested 401 levels,** since `json-exact` spends up to two on a value and an array of values is one
  more, so every value that `--to` writes from a value that `check` accepts can be read back. A deeper document is an
  error: `JSON is nested too deeply`.
- **A file of `json-typed` is not read by the exact formats.** Its objects, such as `{"Circle": {"r": 1.5}}`, have no
  key that names a kind, so the error is `Unknown key "Circle"` with a note that the file may have been written with
  `--to=json-typed`. It is read with `--from=json-typed` and a type, [as below](#reading-back-typed-json).
- **The values are written as they are read.** Each value ends with `;` and a new line. It is on one line if that is at
  most 80 characters wide, not counting the indentation, the name of a member or the `;`. Otherwise it is spread, with
  one member, element or argument to a line, indented by four spaces, and each of those follows the same rule. A name
  or a number is never broken. `--compact` puts every value on one line. A string is written with the escapes of JSON,
  and with `\u00XX` for any other control character, which data-values cannot hold written raw.
- **The values are written as the run goes, and it stops at the first problem.** The values before it have been
  written, and the exit code is 1. A JSON document is read whole before any value of it is written, so a syntax error
  in it writes nothing, but a bad element in an array comes after the elements before it. The lines of `jsonl-exact` are
  read as they come, one at a time, so a line from standard input is converted and written without waiting for the end
  of the input, which is not held in memory, and the lines before a bad one are written. An input that cannot be read
  part way, as when it is not valid UTF-8, is exit code 2 after the lines before that point. The inputs are read one
  at a time as well: a syntax error in an input stops the run there, and an input that cannot be read, which is exit
  code 2, is found after the values of the inputs before it.
- **The options.** `--compact`, `--stdin`, `--config` and `--cache` are accepted. `--to-array`, `-x`,
  `--no-experimental`, `--type` and the options for types are usage errors, exit code 2, since they would have no
  effect.

What comes back is the values and the text of their numbers. It is not the text of the file that was converted:
comments, layout, the spelling of the escapes in a string and the order of the values in a lines file that was
rearranged are not kept. See [decision 38](../decisions/0038-reading-json-exact-back-is-strict.md).

## Reading back typed JSON

`--from=json-typed` and `--from=jsonl-typed` read the natural JSON that `--to=json-typed` and `--to=jsonl-typed` write.
Such JSON does not say what it is: `5` could be a `Nat`, an `Int` or a `Float`, and `"Dot"` could be a constructor of
any enum. So the type is given, with `--type`, and the types are read as `--to=json-typed` reads them. Everything in
the section above applies as well: the values are written as the run goes in the same layout, a problem ends the run
with exit code 1, and the values before it have been written.

```text
constructo convert --from=json-typed --type=Shape --project=. shapes.json > shapes.values
constructo convert --from=jsonl-typed --type='[Shape]' shapes.types -- shapes.jsonl > shapes.values
```

### The type

`--type=TYPE` is required, and is a usage error with the exact formats and with `--to`. `TYPE` is any type of the
grammar of the types, and not only the name of a declared type: `Shape`, `[Shape]`, `Option<Shape>`, `Pair<Nat>` and
`{ a: Nat, b: [String] }`. It is resolved in the root project, with its imports, as the project writes types, so a name
that an import hides or renames is found only as the project knows it. It is checked with the types, before anything is
read, and an error in it is reported with the file `--type` and the position in what was written, as in `ERROR:
Unknown type Shap (--type, line 1, col 1)`. A document is one value of the type: an array is read as the value only if
the type is an array type, so many values are read with `jsonl-typed`, or as one value with `--type='[Shape]'`.

### The types

The types are those of `--project` and of the files that come first among the files, as `--to=json-typed` has them.
The files that come first end at the first of two things, so that the JSON that follows is not read to find out what it
is.

- **A file that does not start a declaration.** Each file is looked at as far as its first token and no further. `enum`
  and `const` start a types file, and the start of a JSON value starts the first JSON file, which ends the types files.
  Everything after it is JSON, and is not looked at again. A file with no token, empty or with only white space and
  comments, is an empty types file and is ignored before the first JSON file, and is JSON after it. As JSON an empty
  file is no values for `jsonl-typed`, and is `Expected a JSON value` for `json-typed`.
- **A `--`.** It ends the types files without looking at any file. The files before it are types files, even an empty
  one, and the files after it, and `--stdin`, are JSON, even an empty one. A JSON file before it is an error, `This file
  comes before --, so it is a types file, but it holds data-values`, exit code 1, and a types file after it is not
  JSON, so it fails when it is read. The options come before the `--`, as nothing after it is an option.

The standard input is JSON, and is read last. A run with no JSON to read, as when the files are all types files, is a
usage error, `There is no JSON to read`, exit code 2.

### The reading

The shapes are those of `--to=json-typed` in reverse, which the type and the JSON decide together. Each value that is
read is type-checked and [validated](type-checking.md#where-clauses) before it is written, and a failure is at the place
in the JSON.

- A string is a bare constructor, or a `String` where the type is one. `{"Circle": {"r": 1.5}}` is a constructor with a
  record. An array is a tuple of the parameters, a tuple with one parameter is its one value, and `{"Ping": []}` is
  `Ping()`. An array body, `{"Users": [...]}`, is read as the elements of the array. The key must be a constructor of
  the enum that the type says, and the error lists them.
- `Bool` and `Option` of the prelude are `true`, `false` and `null`, and the unwrapped value for `Some`. A `null` for
  `Option<Option<T>>` is `None`, since `Some(None)` is never written. A const is never written, as `--to` writes its
  value, and so is not recreated.
- **A number** keeps its digits, which are never parsed, so one of any size is kept. Its text is made that of the
  literal of its type: `5` in the place of an `Int` is `+5`, and in the place of a `Float` is `5.0`, and `1e3` there
  is `1.0e3`.
  A number that the type cannot hold is an error at the number: `The number 1.5 does not fit Nat`, and so is a `-1`
  for a `Nat` or a `1e3` for an `Int`.
- **A date or a time** is a JSON string in the place of one of the four types, read with the rules of the literal, so
  every spelling that the literal accepts is accepted, and its text is kept: `"2026-12-03 14:30z"` for an
  `OffsetDateTime` is `OffsetDateTime@"2026-12-03 14:30z"`. A string that is not valid is an error at the string,
  `Invalid Date`, and anything other than a string is `Expected a string for Date, found a number`.
- **Keys are strict.** A record, and a constructor with a record, has the fields that the type gives and no other, in
  any order, and the values are written in the order of the JSON. An unknown key is an error at the key, which lists the
  fields, a repeated key is an error at the second, and a missing field is an error at the object. A field that is
  [marked as optional](type-checking.md#optional-parts) in a constructor may be missing, and is then left out of the
  value that is written. A tuple that ends in optional parameters may be short of them in the same way. One that is
  short of any other parameter is refused by the check, as `Missing argument alt in Image`, and is reported at the
  value.
- **A name** is written in the shortest form in which the root project can write it, which `check` accepts in that
  project:
  - bare, if it is in scope there, as `Circle`;
  - else through a group of the project, as `lib::Circle`. A name that an import renames is written with its new
    name, and a group whose import hides the name is not used. Where the project is in more than one group, the first
    import in the project-file through which the name is visible is the one used, so the same project always gives
    the same text;
  - else with the full name of its project, as `com.example.lib::Circle`.

  So the `Some`, `None`, `true` and `false` of the prelude are bare, unless the project imports the prelude into a
  group, or renames or hides them.
- **Each value is checked** against the type before it is written, with the same check as `check`, so what is written
  is accepted by `check` with the same types. A problem that the JSON alone cannot show, such as an omitted
  argument that is not optional, is found by that check and is reported at the value.
- **Errors** are at the line and the column of the JSON that is wrong, and say what was expected and what was found:
  `Expected a string for String, found a number`.

### Inputs and memory

The JSON files are read one at a time after the types are checked, so the values of a file are written before a later
file is opened, and a file that cannot be read, which is exit code 2, is found after the values of the files before
it. A types file or a file whose start cannot be read is found before anything is written. A `jsonl-typed` file is
read a line at a time, and needs memory only for the line. A `json-typed` document is parsed whole, since it is one
value, so it needs memory for the document. Large data is for `jsonl-typed`.

### The options

`--type`, `--compact`, `--stdin`, `--config` and `--cache` are accepted, and so are the options for types that
`--to=json-typed` has: `--project`, `--dev`, `--no-dev`, `--prelude`, `--no-prelude`, `--allow-refs`,
`--no-allow-refs`, `--widening`, `--no-widening`, `--infer-limit` and `--default-limit`. The settings are those that
`--to=json-typed` reads. `--to-array`, `-x` and `--no-experimental` are usage errors. See
[decision 39](../decisions/0039-reading-json-typed-back-is-driven-by-a-type.md).

## Reading back `xml`

`--from=xml` reads the XML that `--to=xml` writes, and writes the values as text, as `--from=json-exact` does. The
inputs are `FILES` and then `--stdin`. Each is one document, and the values of all of them are written in order. See
[decision 41](../decisions/0041-reading-xml-back-is-strict-with-a-parser-of-our-own.md).

- **The root is `values`.** Each element in it is a value, in the shape that [`--to=xml` writes](#the-format-xml). A
  document whose root is a value, such as `<nat value="5"/>`, is an error at the root with a note that says to wrap it
  in `<values>`, and so is any other root. `<values/>` is a document with no values, which writes nothing, and exit
  code 0. A file with no document in it, empty or with only white space or comments, is an error: `Expected an element,
  but the document is empty`.
- **The reading is strict.** An element has exactly the attribute that its kind has, `value` for a `nat`, `int`,
  `float` or `string` and `name` for a `const`, a `constructor` and a `field`, and a missing, an unknown or a repeated
  attribute is an error. A leaf has no content. An `array` and a `tuple` hold values, a `record` and a `named` hold
  `field` elements with one value each, and a constructor holds at most one of `record`, `tuple` and `array`, in that
  place, and then a `named` after a `tuple`. A name that is given twice among the fields of a `record` or of a `named`
  is an error at the second, as a repeated key is for JSON. The text of a number must read back as a literal of the kind
  that its element names, so `<int value="5"/>` is an error, with a note that says that it reads as a `nat`, and a name
  has to be one that data-values can have. The lexer and parser of data-values decide all of this, as they do for
  `json-exact`.
- **Only a small subset of XML 1.0 is read,** by a parser of our own, and the rest is refused. It accepts a byte order
  mark, a declaration `<?xml version="1.0" encoding="UTF-8"?>` in which the encoding may be left out, comments, white
  space between elements, and attributes in single or double quotes. It refuses a DOCTYPE, so nothing is declared, and
  every entity other than the five that XML defines, `&amp;`, `&lt;`, `&gt;`, `&quot;` and `&apos;`, which is named in
  the message. It refuses CDATA sections, processing instructions, text between elements, namespaces (a name with a
  colon, and `xmlns`), a declaration that is not version 1.0 or not UTF-8, and `standalone`. Numeric references such as
  `&#10;` and `&#xA;` are read, if they name a character that XML 1.0 can hold. The elements may be nested 601
  levels, since `xml` spends up to three on a value and the root is one more, so every value that `--to=xml` writes
  from a value that `check` accepts can be read back.
- **A literal tab, newline or carriage return in an attribute value is refused.** An XML parser reads one as a space,
  and `--to=xml` never writes one, since it writes `&#9;`, `&#10;` and `&#13;`. So it comes from another tool or from a
  hand edit, and reading it as a space would change a string without a word. The error is at the character, with a note
  that says to write the reference. The white space inside a value, at its ends too, is otherwise kept as it is.
- **The values are written as for `--from=json-exact`:** each ends with `;` and a new line, in the 80-character layout,
  or one to a line with `--compact`.
- **A document is read whole.** A syntax error in it, such as a refused entity or an element that is not closed, writes
  nothing from that document, and an error in a value comes after the values before it, which have been written. The
  run stops at the first problem with exit code 1. An input that cannot be read is exit code 2.
- **The options** are those of `--from=json-exact`: `--compact`, `--stdin`, `--config` and `--cache` are accepted, and
  `--to-array`, `-x`, `--no-experimental`, `--type` and the options for types are usage errors, exit code 2.

What comes back is the values and the text of their numbers, as it is for `json-exact`, and what is not kept is the
text of the file: comments, layout and the spelling of the entities.

## The options `--to` and `--from`

Exactly one of them is required, and giving both or neither is a usage error, exit code 2. The value of each is matched
exactly. `--to` and `--from` each take `json-exact`, `jsonl-exact`, `json-typed`, `jsonl-typed` and `xml`, and these
are the only ones that exist. Any other value is a usage error, exit code 2. A bare `json` is not a format, so that
nobody takes the exact form for the natural one by default. The message starts `ERROR: json is not a format; choose
json-exact (every kind kept, no types)` and goes on to name the others. Any other name, `jsonl` among them, gives
`ERROR: NAME is not a format; choose json-exact, jsonl-exact, json-typed, jsonl-typed or xml`. See
[decision 36](../decisions/0036-two-kinds-of-json.md).

## Settings

`--to-array` and `--compact` are choices for a run and are not settings. The configuration file has no table for the
command. With `--from` an exact format uses no setting, but the file is read and has to be valid. Otherwise it reads
`[global]` and `[experimental]`, and for the typed formats also the keys of `[check]` that are listed
above, as [the configuration file](config-file.md) says. The global options `--config` and `--cache` are accepted. The
file that `--config` names is read and has to be valid, and `--cache` has to be a folder that is not empty. The cache is
used by the typed formats for a project from a repository, and otherwise neither is used.

## Exit codes

| Code | When                                                                                          |
|------|-----------------------------------------------------------------------------------------------|
| 0    | The values were converted, with or without a warning.                                         |
| 1    | An input has a syntax error, a name is given twice, text that `xml` cannot write, or for      |
|      | a document format there is no value to convert. With `--from`, JSON or XML that is not valid, |
|      | or is not what the format or the type says. For the exact formats and `xml` an input that is a      |
|      | types file. For the typed formats an error in the types or in `--type`, a type error,         |
|      | a failed `where`, `Some(None)`, or a project that does not match its lock.                    |
| 2    | An option is not understood, `--to` and `--from` are both given or neither, the format is not |
|      | one, `--to-array` is given with a lines format, `xml` or `--from`, an option for types is     |
|      | given with a format that needs none, `--type` is missing or is not wanted, there are no       |
|      | inputs or no JSON, one cannot be read, the project or the settings file is bad, or the output |
|      | cannot be written.                                                                            |

## Related

- [The check command](check-command.md), for how the inputs are read, and how types files and values files are told
  apart.
- [The exit codes](exit-codes.md) and [the configuration file](config-file.md).
- [Validity checks](validity-checks.md), [type checking](type-checking.md) and
  [resolving identifiers](resolving-identifiers.md), for the checks that the typed formats make before they convert.
- [The codegen command](codegen-command.md), whose codec writes the names in the form that the typed formats write.
- Decisions 18, 35, 36, 37, 38 and 39, in `docs/decisions/`.
