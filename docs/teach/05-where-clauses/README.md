# Lesson 05: Where Clauses

## Overview

So far our types have described the shape of the data: which fields there are,
and what type each one has. But some rules are about the values themselves and
we illustrate this with a new example, in which we record the loan of a book,
its title, ISBN, the date it was lent and the date it was returned. However a
book cannot be returned before it has been lent and we would like to capture
that. And, additionally, not any String can be an ISBN; we would like to
restrict it to a pattern.

A `where` clause allows us to state rules like these, so that `constructo check`
enforces them. This lesson shows how we can add these to the basic BookLoan type
to improve the representation.

## Prerequisites

You need `constructo` 0.4.0 or later, which
[lesson 00](../00-getting-started/README.md) explains how to install, and you
need to have met types and values in
[lesson 01](../01-preferences-file/README.md). You do not need any Rust.

Make a new folder and create the files in it as we go. The finished versions
are in this lesson's folder, [loan.types](loan.types) and
[loan.values](loan.values).

## The plain type

A loan records the title and ISBN of the book, the date it was lent and the
date it was returned. Put this in `loan.types`:

```
enum BookLoan =
    BookLoan { book_title: String, isbn: String, lent: Date, returned: Option<Date> };
```

`Date` is one of the built-in types, and we write a date as
`Date@"2026-12-01"`. A book that is still out has no return date, so
`returned` is an `Option<Date>`: either `Some` date, or `null` for none.

Now put a loan in `loan.values`:

```
BookLoan {
    book_title: "Dune",
    isbn: "978-0-441-17271-9",
    lent: Date@"2026-12-01",
    returned: Some(Date@"2026-11-10"),
};
```

Check it:

```console
$ constructo check loan.types loan.values
```

No output means that all is well. But look at the dates: the book came back
three weeks before it was lent! Every field has the right type, so there is
nothing for `constructo` to object to.

## A rule about the dates

The rule is that a book is returned on or after the day that it is lent, if it
has been returned at all. We add it to the constructor with `where`. Change
`loan.types` to:

```
enum BookLoan =
    BookLoan { book_title: String, isbn: String, lent: Date, returned: Option<Date> }
    where match returned {
        Some(r) => r >= lent,
        None => true,
    };
```

The `where` is followed by an expression that must be `true` for every
`BookLoan`. In it, the names of the fields stand for their values.

We cannot compare `returned` with `lent` directly, because `returned` may hold
no date. So we use `match` to look at the two cases:

- `Some(r)`: there is a return date, which we call `r`, and it must not be
  earlier than `lent`.
- `None`: the book is still out, and there is nothing to check. (`None` is
  another name for `null`.)

Check the same values again:

```console
$ constructo check loan.types loan.values
ERROR: BookLoan fails its where clause: match returned { Some(r) => r >= lent, None => true, }, with returned = Some(Date@"2026-11-10"), lent = Date@"2026-12-01" (loan.values, line 1, col 1); the where is at loan.types, line 3, col 11
```

That is one long line, and it tells us a lot: which rule failed, the values
that it failed with, where the loan is, and where the rule is.

The month was mistyped. Change the return date in `loan.values` to
`Date@"2026-12-10"` and check again. Then try a book that is still out, with
`returned: null`. Both pass.

## A rule about the ISBN

An ISBN is made of digits, usually with hyphens between groups of them. We can
describe that with a _regular expression_, a pattern that a string can be
matched against. Here `[0-9-]` means "a digit or a hyphen", and the `+` after
it means "one or more of them".

We join this rule to the first one with `and`. Change `loan.types` to:

```
enum BookLoan =
    BookLoan { book_title: String, isbn: String, lent: Date, returned: Option<Date> }
    where match returned {
        Some(r) => r >= lent,
        None => true,
    }
    and isbn =~ full Regex@"[0-9-]+";
```

Read `=~ full` as "matches, from end to end". A pattern is written as
`Regex@"..."`, much as a date is written as `Date@"..."`. The word `full` says
that the whole string must match, not just some part of it, and `=~` always
needs a word like this so that there is no doubt which is meant.

Both of our loans still pass. Now try some other ISBNs in `loan.values`. This
one is real: it is a ten-digit ISBN, and the last character of those can be an
`X`:

```
    isbn: "0-8044-2957-X",
```

```console
$ constructo check loan.types loan.values
ERROR: BookLoan fails its where clause: isbn =~ full Regex@"[0-9-]+", with isbn = "0-8044-2957-X" (loan.values, line 1, col 1); the where is at loan.types, line 7, col 9
```

Notice that the message names only the condition that failed, the one about
the ISBN, and not the whole `where` clause.

So our pattern rejects a good ISBN. It also accepts a bad one: `isbn: "---"`
passes, although it has no digits at all. Let's improve it:

```
    and isbn =~ full Regex@"[0-9][0-9-]*[0-9X]";
```

This says: a digit, then any number of digits and hyphens (`*` means "none or
more"), and finally a digit or an `X`. Now the ten-digit ISBN passes, and
`---` does not:

```console
$ constructo check loan.types loan.values
ERROR: BookLoan fails its where clause: isbn =~ full Regex@"[0-9][0-9-]*[0-9X]", with isbn = "---" (loan.values, line 1, col 1); the where is at loan.types, line 7, col 9
```

This is still a simplification. A real ISBN has ten or thirteen digits, and its
last digit is a check on the others, and our pattern looks at neither. Constructo
is not a fully-fledged programming language, so it is not always possible to 
perfectly capture complicated constraints.

## Recap, What We Learned

- **A `where` clause** states a rule that the values of a constructor must
  satisfy, and `constructo check` enforces it.
- **The names of the fields** stand for their values in the rule.
- **`match`** looks at each case of an `Option`.
- **`=~ full`** matches the whole of a string against a regular expression.
- **`and`** joins rules, and an error names the one that failed.

## Things to try

- Lend a book and return it on the same day. Does it pass? What would you change
  so that it did not?
- Require the title to be something other than the empty string.
- Insist that no book is lent before the library opened, on a date of your
  choosing.

## Where to go next

The other `constructo` commands that use the types, such as `query`, check the
`where` clauses of the values that they read, too. The
[type-checking spec](../../specs/type-checking.md#where-clauses) describes
everything that a `where` clause can say.

There is a side-quest for this lesson,
[more where clauses](../05a-more-where-clauses/README.md), which matches the
rules of a JSON Schema.
