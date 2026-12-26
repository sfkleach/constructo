# 0069 - A constructor may constrain its values with a `where` clause, 2026-12-24

## Issue

**Fork.** Types say what shape a value has, and a schema often has to say more, as that one field is less than another
or that a string is a colour. The record was written after `check`, `convert` and `query` were done, and before the
generated code, and was amended when that was. The details are those of the decisions of `docs/tasks/done/2026-12-03-where-clause/where-clause.md`.

## Factors

- **A constraint often relates two fields,** which a list of keywords on each field cannot say.
- **There is already a language of expressions,** the query language, with its checker and evaluator.
- **A mistake in a schema should be found when it is read,** and not when a value happens to reach it.
- **The generated code has to make the same judgement** as `constructo` does.
- **A message has to say what was wrong,** and not only that a long condition was false.

## Decision

- **A `where` follows a constructor and is an expression of the query language.** Anything that it needs is added to
  queries too, so there is one language and one checker. That checker was made to refuse operands that do not fit, which
  refuses some queries that ran before.
- **It sees only the value that it constrains,** so a value is valid or not wherever it is.
- **It is checked when its types file is read,** and on a generic type with the parameters unknown, so it is good
  whatever type is chosen.
- **Values are validated inside out,** and the first false part of the top-level `and`s is reported.
- **Consts are validated when they are read, and defaults where they are used.**
- **The generated code checks it too,** as
  [decision 70](0070-generated-code-validates-with-the-evaluator-of-check.md) says.

## Consequences

- The meaning of a schema now rests on the query language, so a change to an operator can change which values are valid.
  Another implementation has to implement that language, or a large part of it.
- The time and the memory that validating takes are not limited by the clause. A global limit on memory is a task of its
  own.
- A constraint that several constructors share is repeated, or written once as a const.
- A constraint across a document, such as that names are unique, cannot be written on a value that does not hold them
  all.

## Options and Outcome

1. **A `where` in the query language. Chosen.**
2. Fixed keywords on fields, as in JSON Schema.
3. A smaller language only for constraints.

## Pros and Cons of Options

### Option 1: the query language

- Pros: one language to learn, and a checker and evaluator that exist. It can relate fields and walk recursive values.
- Cons: a large language to reproduce in generated code and elsewhere, and clauses whose cost cannot be told in advance.

### Option 2: fixed keywords

- Pros: simple to implement and to translate, and bounded in cost.
- Cons: cannot say how two fields relate, and every new kind of constraint needs a new keyword.

### Option 3: a smaller language

- Pros: could be bounded, and easier to generate code from.
- Cons: a second language that looks like the first and differs from it, with a checker of its own.

## Additional Notes

Checking a generic clause at each use, as C++ templates are checked, was rejected: the errors are far from their cause,
and the generated Rust would need bounds that the types never declared.
