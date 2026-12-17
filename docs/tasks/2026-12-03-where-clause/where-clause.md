# Task: Pre-conditions on constructor arguments

## Objective

To be able to restrict the range of values accepted by a constructor, so
we can easily express common restrictions such as ranges, one field
preceding another, and so on. This is equivalent to being able to specify
the pre-conditions on the arguments.

Please note that all vision statements are provisional and represent an initial
attempt to visualise the completed feature but made at the point of maximum
ignorance. They should not be regarded as a final specification but a good faith
attempt to capture intent and design.

## Motivation and Vision

Constructo data-types are intended to fulfil the same function for data-values as a JSON schema fulfils for JSON documents. I am satisfied that enums properly capture structure but JSON schemas often include useful constraints such as ordering or string patterns.

I am thinking of the `where QUERY` clause being attached to the constructors of
variants, with the QUERY syntax being drawn from the query language we have
already developeed.

```
enum Foo = 
  Bar(x: Nat, y: Nat, hex: String) 
  where x < y && hex =~ ⫽#([0-9a-fA-F]{3}){1,2}⫽
```

Side-conditions can be composed with the same operators as Rust uses, which
is an ugly choice but alignment with Rust is a design principle (although
balanced by the minimisation of overloading principle.) However, in a concession
to readbility, we also allow Pythonic equivalents:

- short-circuit conjuction: `&&` and `and`
- short-circuit disjuction: `||` and `or`
- negation: `!` and `not`
- exclusive-or: `!=`

N.B. The boolean operators `^`, `&` and `|` are not included as they are too
easily confusible with the bitwise-operators from C/C++. [We strive to minimise
operator overloading and consider Rust's decision to repurpose the bitwise 
operators a rare questionable design choice.]

Comparisons use the Rust/C/C++/C# set: `==`, `!=`, `<`, `<=`, `>`, `>=`.

Membership uses the `in` and `not in` operators, borrowed from Python. The
alternative `.contains()` should be equivalent.

See the worked example [here](schema-as-types.md) for a more elaborate version
showing these features working together.

### Regexp Literals and Operators

Regexp literals use the `⫽` as a quote character. Equivalently @re"..." using the extended literal syntax. It uses i-regexp syntax between the quotes.

Because the i-regexp syntax does not include leading/trailing anchors (`^`/`$`)
we have a set of regexp operators:

- `=~ REGEXP` for whole string match
- `=~ full` also for whole string match
- `=~ substring REGEXP` for substring match
- `=~ prefix REGEXP` for prefix match
- `=~ suffix REGEXP` for suffix match

