# Task: A gap analysis of Constructo types against JSON Schema

## Objective

List what JSON Schema can express that Constructo types, with the `where`
clauses of `docs/tasks/done/2026-12-03-where-clause/`, cannot, and decide for each
gap whether to close it, leave it to another tool, or leave it out on purpose.

## Motivation

Constructo types are meant to do for data-values what a JSON Schema does for
JSON documents. Enums capture structure, and `where` clauses add constraints on
a single value. JSON Schema is mature and goes further, and people who come to
Constructo from it will look for what they are used to.

While designing the `where` clause it was decided that a `where` sees only the
value that it constrains, so constraints across a document, such as unique ids
or a reference that must name an existing value, are out of its scope. That is
one known gap, and there will be others.

## To cover

- The validation keywords of the current draft (2020-12): the type, numeric,
  string, array and object keywords, including `uniqueItems`, `contains` with
  `minContains` and `maxContains`, `dependentRequired`, `dependentSchemas`,
  `propertyNames`, `patternProperties` and `additionalProperties`.
- The applicators and composition: `allOf`, `anyOf`, `oneOf`, `not`, and `if`,
  `then` and `else`.
- References and reuse: `$ref`, `$defs`, `$dynamicRef` and recursive schemas.
- `format`, such as `date`, `date-time`, `email` and `uri`, against the basic
  types and `where`.
- Annotations, such as `title`, `description`, `default`, `examples`,
  `deprecated`, `readOnly` and `writeOnly`.
- Constraints across a document, which a `where` clause does not reach.
- Whether a conversion between the two, in either direction, is worth having,
  and how far it could go.

## Outcome

A document in `docs/` with a table of the gaps and a decision on each, and tasks
in `docs/tasks/todo/` for the gaps that are to be closed.
