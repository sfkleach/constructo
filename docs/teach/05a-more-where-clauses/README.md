# Lesson 05a: More Where Clauses

## Overview

In lesson 05 we used `where` to state two rules about the loan of a book. In
this side-quest we go further and see how much of a
[JSON Schema](https://json-schema.org/) we can express with Constructo types
and `where` clauses. You do not need to know JSON Schema: it is a widely used
way of describing what a piece of JSON data may contain. Constructo types also try
to describe what a Constructo value may contain, so play a very similar role.
So it is instructive to compare the two.

## Prerequisites

You need `constructo` 0.4.0 or later, and you need to have done
[lesson 05](../05-where-clauses/README.md). You do not need any Rust.

Make a new folder and create the files in it as we go. The finished versions
are in this lesson's folder, [account.types](account.types) and
[account.values](account.values).

## The account

We want to describe an account on a Git hosting service:

- A **username** of 3 to 20 characters, which starts with a lowercase letter
  and continues with lowercase letters, numbers and underscores. The names
  `admin`, `root` and `system` are reserved.
- A **password** of at least 12 characters, with at least one uppercase
  letter, one lowercase letter and one digit.
- Perhaps a **branch**, the one most recently pushed, which is `main` or starts
  with `feature/` or `fix/`.

As a JSON Schema, this is:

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

## The shape first

Put the type in `account.types`:

```
enum Account = Account { username: String, password: String, branch: Option<String> };
```

and an account in `account.values`:

```
Account {
    username: "alice_1",
    password: "Sup3rSecretPass",
    branch: Some("feature/login"),
};
```

```console
$ constructo check account.types account.values
```

There is one difference from the schema already. In JSON Schema, `branch` can
be left out altogether, because it is not in the `required` list. In a
Constructo record every field is written, so an account with no branch says
`branch: null`, and one with a branch says `branch: Some("main")`.

## The username

Change `account.types` to:

```
enum Account = Account { username: String, password: String, branch: Option<String> }
    where username =~ full ⫽[a-z][a-z0-9_]*⫽
    and username.char_count() in 3..=20
    and not(username in ["admin", "root", "system"]);
```

There is a new way to write a pattern here: `⫽[a-z]⫽` is short for
`Regex@r"[a-z]"`, where the `r` means that a backslash is just a backslash. The
character `⫽` is hard to type, so copy it, or write `Regex@"..."` instead.

The three rules are:

- **`=~ full`** matches the whole of the username. That does the job of `^` and
  `$` in the schema's pattern.
- **`char_count()`** counts the characters, and **`3..=20`** is the range from
  3 to 20, including both ends. Together they are `minLength` and `maxLength`.
- **`not(... in [...])`** is true if the username is not in the list, which is
  the job of `not` and `enum`.

Try a reserved name, `username: "root"`:

```console
$ constructo check account.types account.values
ERROR: Account fails its where clause: not(username in ["admin", "root", "system"]), with username = "root" (account.values, line 1, col 1); the where is at account.types, line 4, col 9
```

Then try a short one, `username: "al"`:

```console
$ constructo check account.types account.values
ERROR: Account fails its where clause: username.char_count() in 3..=20, with username.char_count() = 2 (account.values, line 1, col 1); the where is at account.types, line 3, col 9
```

Put the username back to `"alice_1"`.

## The password

Add the password rules to the end of the `where`:

```
enum Account = Account { username: String, password: String, branch: Option<String> }
    where username =~ full ⫽[a-z][a-z0-9_]*⫽
    and username.char_count() in 3..=20
    and not(username in ["admin", "root", "system"])
    and password.char_count() >= 12
    and password =~ substring ⫽[A-Z]⫽
    and password =~ substring ⫽[a-z]⫽
    and password =~ substring ⫽[0-9]⫽;
```

Here we use **`=~ substring`**, which is true if the pattern matches any part of
the string. The schema's `allOf` is simply `and`.

Try a password with no digit, `password: "SuperSecretPass"`:

```console
$ constructo check account.types account.values
ERROR: Account fails its where clause: password =~ substring ⫽[0-9]⫽, with password = "SuperSecretPass" (account.values, line 1, col 1); the where is at account.types, line 8, col 9
```

Look at what that message shows: the password itself. Showing the values is a
great help with most data, but a rejected password now appears on the screen,
and in any log that keeps the output. Take care where the output goes when a
field is secret.

Put the password back to `"Sup3rSecretPass"`.

## The branch

The last rule is about a field that might be missing, so we use `match`, as we
did for the return date in lesson 05:

```
enum Account = Account { username: String, password: String, branch: Option<String> }
    where username =~ full ⫽[a-z][a-z0-9_]*⫽
    and username.char_count() in 3..=20
    and not(username in ["admin", "root", "system"])
    and password.char_count() >= 12
    and password =~ substring ⫽[A-Z]⫽
    and password =~ substring ⫽[a-z]⫽
    and password =~ substring ⫽[0-9]⫽
    and match branch {
        Some(b) => b =~ full ⫽main|(feature|fix)/.+⫽,
        None => true,
    };
```

The pattern `main|(feature|fix)/.+` means "`main`, or else `feature` or `fix`,
followed by a `/` and at least one more character". It does the job of the
schema's `anyOf`.

Try `branch: Some("dev")`:

```console
$ constructo check account.types account.values
ERROR: Account fails its where clause: match branch { Some(b) => b =~ full ⫽main|(feature|fix)/.+⫽, None => true, }, with branch = Some("dev") (account.values, line 1, col 1); the where is at account.types, line 9, col 9
```

And try `branch: null`, which passes. We now have everything that the schema
said.

## What Constructo cannot say

JSON Schema is mature, and it can express things that Constructo cannot yet.
A couple of examples of this might be:

- **Objects with arbitrary keys.** A schema can describe an object whose keys
  are not known in advance, with `patternProperties` or `propertyNames`.
  Constructo has no map type yet, so every field has to be named.
- **Annotations.** A schema can carry a `title`, a `description`, a `default`
  or a `deprecated` mark that tools can read. A types file only has comments.

Some things take more words than in JSON Schema, but can be done. JSON Schema
says that the items of an array are all different with `uniqueItems`. We can
say it with `all`, `filter` and `count`:

```
enum Tags = Tags { tags: [String] }
    where tags.iter().all(|t| tags.iter().filter(|u| u == t).count() == 1);
```

This reads "for every tag `t`, exactly one tag is equal to `t`".

## Recap, What We Learned

- **`where`** can express many of the constraints of a JSON Schema.
- **`char_count()`** and **ranges** limit the length of a string.
- **`in` and `not(...)`** test whether a value is one of a list.
- **`=~ full`** and **`=~ substring`** match all or part of a string.
- **Messages show values,** so take care with secrets.

## Things to try

- Allow capital letters in usernames, and see what else you might want to
  change.
- Require a punctuation character in the password.
- Add `release/` to the kinds of branch.

## Where to go next

The [type-checking spec](../../specs/type-checking.md#where-clauses) describes
everything that a `where` clause can say. To carry on with the main questline,
go back to [lesson 05](../05-where-clauses/README.md).
