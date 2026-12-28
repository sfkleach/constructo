# Task: Add Lesson 05a, extending our use of where clauses

## Motivation

The goal of this lesson is to show how we can use Contructo types to 
achieve many of the same effects as a JSON Schema.

## Example Schema

Here is a schema that captures some basic information about an account on
a git host:

- The username which is 
    - at least 3 characters and no more than 20 in length
    - starts with a lowercase letter and continues with lowercase letters, numbers and underscores
    - but does not match the reserved account names (admin, root, or system)
- Password
    - at least twelve characters long
    - contains at least one uppercase and lowercase letters
    - contains at least one digit
- Optional branch name (e.g. most recently pushed)
    - either `main` or a `feature/*` or `fix/*` branch


```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Account",
  "type": "object",
  "properties": {
    "username": {
      "type": "string",
      "minLength": 3,
      "maxLength": 20,
      "pattern": "^[a-z][a-z0-9_]*$",
      "not": { "enum": ["admin", "root", "system"] }
    },
    "password": {
      "type": "string",
      "minLength": 12,
      "allOf": [
        { "pattern": "[A-Z]" },
        { "pattern": "[a-z]" },
        { "pattern": "[0-9]" }
      ]
    },
    "branch": {
      "type": "string",
      "anyOf": [
        { "const": "main" },
        { "pattern": "^(feature|fix)/.+$" }
      ]
    }
  },
  "required": ["username", "password"]
}
```

## Translation into Constructo type with where constraints

```
enum Account = Account{ username: String, password: String, branch: Option<String> }
    where username =~ full ⫽[a-z][a-z0-9_]*⫽
    and username.char_count() in 3..=20
    and not(username in ["admin", "root", "system"])
    and password.char_count() >= 12
    and password =~ substring ⫽[A-Z]⫽
    and password =~ substring ⫽[a-z]⫽
    and password =~ substring ⫽[0-9]⫽
    and match branch {
        Some(b) => b =~ full ⫽main|(feature|fix)/.+⫽,
        None => true
    };
```

## Gap

JSON Schemas are a mature and proven technology, and Constructo can't capture all the rules that a JSON schema can
express. Give these two examples:

- **Objects with arbitrary keys** (`patternProperties`, `propertyNames`, or `additionalProperties` with a schema). JSON
  Schema can describe an object whose keys are not known in advance. Constructo has no map type yet, so every field has
  to be named.
- **Annotations** (`title`, `description`, `default`, `deprecated`). A schema can carry documentation that tools can
  read. A Constructo types file only has comments.

`uniqueItems` is not a gap, but it is wordier than in JSON Schema, and makes a good example of what a `where` can do:

```
enum Tags = Tags { tags: [String] }
    where tags.iter().all(|t| tags.iter().filter(|u| u == t).count() == 1);
```

The full comparison is left to the
[gap analysis task](../todo/2026-12-17-json-schema-gap-analysis/json-schema-gap-analysis.md).

## Decisions

- **The optional branch is `Option<String>` in a record.** A value with no branch writes `branch: null`, and one with a
  branch writes `branch: Some("main")`. Say that this differs from JSON Schema, where the property can be left out.
- **Usernames allow underscores,** as the schema does.
- **The gap examples** are the two above.
- **Say that a failed rule prints the value,** so a rejected password appears in the output, and in any log that
  captures it. The values help with most data, but take care where the output goes when a field is secret. Hiding
  values would be a new feature, so the lesson does not go into it.

## Notes for the author

- The translation was checked with `constructo` 0.4.0.
