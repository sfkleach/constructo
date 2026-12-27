# Lesson 04b: Querying Recursive Data

## Overview

In lesson 02b we used `constructo query` to pull the bookmarks out of a
preferences file. The bookmarks were in an array, and `flat_map` spread them
out. But the quiz of lesson 04 is a tree: a question leads to more questions,
and those to more again, as deep as the quiz has grown. Arrays and paths of
fields cannot search a tree of any depth.

In this side-quest we use `walk_match`, which visits every node of a tree, to
find all the answers that the quiz can guess.

## Prerequisites

You need to have met the quiz and its project in
[lesson 04](../04-projects/README.md), and `constructo query` in
[lesson 02b](../02b-querying-bookmarks/README.md). You do not need any Rust.
You need `constructo` 0.4.0 or later.

This folder has its own copies of the four files of the finished project in
lesson 04: [constructo.toml](constructo.toml), [quiz.types](quiz.types),
[submissions.types](submissions.types) and [quiz.values](quiz.values). Run the
commands below from inside this folder. Every query names the project with
`--project=.`, just as `constructo check` did in lesson 04, so that the types
are known.

## A reminder of the quiz

The tree is the type `Node` in `quiz.types`. A node is a question, with a node
for each reply, or an answer, which is a leaf:

```
enum Node =
    Question {
        text: String,
        yes: Node,
        no: Node,
        submitted: Submission,
        tally: Tally,
        alternatives: [Alternative],
    },
    Answer {
        thing: String,
        submitted: Submission,
    };
```

`quiz.values` holds a small quiz. Its first question is "Is it alive?". If the
reply is yes, it asks "Does it bark?", which leads to the answers "a dog" and
"a cabbage". If the reply is no, it guesses "a pebble".

## Following a path

We already know how to follow fields with `map`. To get to the dog, we take the
`yes` of the first question, then the `yes` of that, then its `thing`:

```console
$ constructo query --project=. -e '#values.map(|q| q.yes.yes.thing)' quiz.values
"a dog";
```

That works because we know the shape of the tree. But the same path does not
fit every branch. The `no` of the first question is an answer, and an answer
has no `yes`:

```console
$ constructo query --project=. -e '#values.map(|q| q.no.yes)' quiz.values
ERROR: This record has no field yes (quiz.values, line 18, col 9)
```

And the quiz grows every time someone teaches it something new, so we cannot
write a path for every depth that it might reach. We need something that finds
its own way down.

## Walking the tree

The method `walk_match` visits every node of a tree. We only have to tell it
how to get from a node to its children:

```
|Question { yes, no, .. }| [yes, no]
```

Read this as "if the node is a question, its children are its `yes` and its
`no`". The `..` means that we do not care about the other fields. The
parameter is a _pattern_, as in a `match`, and a node that does not match it
has no children. An answer does not match, so the walk stops at the answers
without our having to say so.

Let's count the nodes that the walk visits:

```console
$ constructo query --project=. \
    -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).count()' \
    quiz.values
5;
```

Five: two questions and three answers. (The `\` at the end of a line tells the
shell that the command carries on on the next line.)

The walk gives us the node that it starts from first, then everything under its
`yes`, and then everything under its `no`. So the nodes come in the order that
you would read them in `quiz.values`.

## Picking out the answers

The walk gives us a stream of nodes, both questions and answers. To keep only
the answers, we use `filter_match`. Like `walk_match`, it takes a pattern, and
it drops every value that does not match:

```console
$ constructo query --project=. \
    -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thing, .. }| thing)' \
    quiz.values
"a dog";
"a cabbage";
"a pebble";
```

Read the query from left to right: take the values, walk every node of each,
and give the `thing` of each node that is an answer. If someone adds a question
deep inside the quiz, the same query finds its answers, with no change.

As in lesson 02b, `-r` writes the answers as plain text, ready for other
tools:

```console
$ constructo query --project=. -r \
    -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thing, .. }| thing)' \
    quiz.values
a dog
a cabbage
a pebble
```

## More from the same walk

The walk is the same whatever we are looking for. Only what comes after it
changes. To get the questions instead of the answers, we change the pattern of
`filter_match`:

```console
$ constructo query --project=. -r \
    -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Question { text, .. }| text)' \
    quiz.values
Is it alive?
Does it bark?
```

A field that every kind of node has needs no pattern at all. Questions and
answers both have a `submitted` field, so `map` can read it from any node. Sent
through `sort` and `uniq -c`, it tells us who added how much of the quiz:

```console
$ constructo query --project=. -r \
    -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).map(|n| n.submitted.by)' \
    quiz.values | sort | uniq -c
      3 alex
      2 sam
```

A pattern can also look inside a node. This one matches only the answers that
alex added:

```console
$ constructo query --project=. \
    -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thing, submitted: Submission { by: "alex", .. } }| thing)' \
    quiz.values
"a dog";
"a pebble";
```

## Catching mistakes

Suppose we misspell `thing`:

```console
$ constructo query --project=. \
    -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thng, .. }| thng)' \
    quiz.values
ERROR: Answer has no field thng (<query>, line 1, col 81)
```

The project gives the types, and the pattern names the constructor `Answer`,
so `constructo` knows that there is no such field before it reads a single
value. The message points into the query, at the mistake.

The closure's parameter matters too. Suppose we leave out the pattern, and
ask every node for its `yes` and `no`:

```console
$ constructo query --project=. -e '#values.walk_match(|n| [n.yes, n.no]).count()' quiz.values
ERROR: This record has no field yes (quiz.values, line 6, col 14)
```

A plain name such as `n` matches every node, answers included, and an answer has
no `yes`. The message points at the first answer that the walk reached, "a dog".
That is why we write the pattern `Question { yes, no, .. }`: it matches only
questions, so the walk asks nothing of an answer.

A walk can also go wrong in a way that would never end. This closure says that
the child of every node is the node itself:

```console
$ constructo query --project=. -e '#values.walk_match(|n| [n]).count()' quiz.values
ERROR: This walk visited more than 76 values, which is 2 times the 38 nodes of the value that it started from; raise --walk-factor if the closure builds new values (quiz.values, line 2, col 1)
```

Every walk has a budget: it may visit at most twice as many values as there are
in the value that it started from, counting every part of it. A walk that
follows the tree visits each part at most once, so it never comes near the
budget, and the budget only stops a walk like this one.

## Recap, What We Learned

- **A path of fields** works only when we know the shape of the tree.
- **`walk_match`** visits every node of a tree. Its closure gives the children
  of a node, and a node that does not match its pattern has none.
- **`filter_match`** keeps the values that match a pattern and drops the rest.
- **A pattern** can name a constructor, leave out fields with `..`, and look
  inside a value.
- **A walk has a budget,** so a closure that never stops finding children is
  stopped.

## Things to try

- Find the text of every alternative question. The alternatives are not
  children of a node, so the walk does not visit them. Pick out the
  `alternatives` of each question, spread them out with `flat_map`, and take
  their `text`.
- Find the questions that more people have answered yes than no, using their
  `tally`. Hint: `filter_match` can give back a record, such as
  `{ text: text, tally: tally }`, for a `filter` to look at.
- Add a question to `quiz.values` that tells a cabbage from a cat, as in
  lesson 04a, and run the queries again. They find the new nodes without any
  change.

## Where to go next

The [query spec](../../specs/query-command.md) describes the rest of the query
language, including `--walk-factor`.

If you would rather play the game than query it, the other side-quest of
lesson 04, [playing the game](../04a-playing-the-game/README.md), reads the
quiz into a Rust program.
