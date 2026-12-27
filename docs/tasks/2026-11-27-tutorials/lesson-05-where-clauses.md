# Task: Lesson 05 - Where Clauses

**Note to author: this lesson introduces the `where` clause, which constrains
the values that a constructor accepts. It records the loan of a book and its
return. It needs no Rust.**

## Overview

Types describe the shape of the data, but some rules are about the values: a
book cannot be returned before it is lent, and an ISBN is not just any string. A
`where` clause lets the types file state such rules, so that `constructo check`
enforces them.

## A route to it

Build the types up a step at a time, running `constructo check loan.types loan.values` after each one.

### 1. The plain type

```
enum BookLoan =
    BookLoan { book_title: String, isbn: String, lent: Date, returned: Option<Date> };
```

with a loan that is wrong, although nothing says so yet:

```
BookLoan {
    book_title: "Dune",
    isbn: "978-0-441-17271-9",
    lent: Date@"2026-12-01",
    returned: Some(Date@"2026-11-10"),
};
```

The check passes, since every field has the right type.

### 2. The date rule: `where` and `match`

A book is returned on or after the day that it is lent, if it has been returned at all:

```
enum BookLoan =
    BookLoan { book_title: String, isbn: String, lent: Date, returned: Option<Date> }
    where match returned {
        Some(r) => r >= lent,
        None => true,
    };
```

The same values now fail, and the message shows the two dates:

```
ERROR: BookLoan fails its where clause: match returned { Some(r) => r >= lent, None => true, }, with returned =
Some(Date@"2026-11-10"), lent = Date@"2026-12-01"
(loan.values, line 1, col 1); the where is at loan.types, line 3, col 11
```

The tool writes this message on one line, although we break it in two to help
readability. Now try correcting the date to `2026-12-10`, and check a loan with
`returned: null` too.

### 3. The ISBN rule: `=~ full` and `and`

```
enum BookLoan =
    BookLoan { book_title: String, isbn: String, lent: Date, returned: Option<Date> }
    where match returned {
        Some(r) => r >= lent,
        None => true,
    }
    and isbn =~ full Regex@"[0-9-]+";
```

`full` says that the pattern must match the whole of the string; `=~` always needs such a word. The message of a failure
names only the condition that failed, here the one about the ISBN.

This simple pattern has two weaknesses, which the reader can find by trying them:

- It accepts `---`.
- It rejects `0-8044-2957-X`, a real 10-digit ISBN, since its check digit is `X`.

Then improve it, which fixes both:

```
    and isbn =~ full Regex@"[0-9][0-9-]*[0-9X]";
```

It is still a simplification: it does not count the digits or verify the check digit. Say so.

## Notes for the author

- These commands and their output were tried with `constructo` 0.4.0. The position of the `where` in a message depends
  on the layout of `loan.types`, so copy the messages from the finished files.
- The folder would be `docs/teach/05-where-clauses/`. Add it to the main questline in `docs/teach/README.md`.
- Point the reader to the [type-checking spec](../../specs/type-checking.md#where-clauses) for what
  else a `where` can say.
