# Task: Lesson 04b, querying recursive data

This side-quest follows [lesson 04](../../teach/04-projects/README.md), where the quiz of the animal, vegetable or
mineral game was written as a recursive type, and [lesson 02b](lesson-02b-querying-bookmarks.md), where the reader
met `constructo query`. It needs no Rust.

## Walking a tree

In previous lessons we have learned how to iterate across the members of a
linear array - and even nested arrays. But recursive data types form trees
of arbitrary depth and cannot be thoroughly searched like that. So for this
lesson we are going to reuse our animal-mineral-vegetable game and show
how to extract all the answers from the quiz.

## The query to reach

```console
$ constructo query --project=. -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thing, .. }| thing)' quiz.values
"a dog";
"a cabbage";
"a pebble";
```

## Recap

In lesson 04 we introduced a recursive type to represent the quiz. It is in two files of the project `teach.quiz`.
`quiz.types` has the tree:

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

enum Tally = Tally { answered_yes: Nat, answered_no: Nat };

enum Alternative = Alternative { text: String, submitted: Submission };
```

and `submissions.types` has the record of who added what, and when:

```
enum Submission = Submission { by: String, on: Date };
```

`quiz.values` is a tree of two questions and three answers: "Is it alive?", whose `yes` is "Does it bark?", with
the answers "a dog" and "a cabbage", and whose `no` is the answer "a pebble".

## A route to it

Run each step from the folder of the quiz. Every query names the project with `--project=.`, as lesson 04 did for
`check`, so the types are known.

1. **A path into the tree works only if we know its shape.** `map` can follow fields as far as we like:

   ```console
   $ constructo query --project=. -e '#values.map(|q| q.yes.yes.thing)' quiz.values
   "a dog";
   ```

   But the same path does not fit every branch. The `no` of the first question is an answer, which has no `yes`:

   ```console
   $ constructo query --project=. -e '#values.map(|q| q.no.yes)' quiz.values
   ERROR: This record has no field yes (quiz.values, line 18, col 9)
   ```

   And a quiz grows: we cannot write a path for every depth that it might reach.

2. **`walk_match` visits every node.** We tell it how to get from a node to its children, and it does the rest:

   ```
   |Question { yes, no, .. }| [yes, no]
   ```

   Read this as "if the node is a question, its children are its `yes` and its `no`". The parameter is a pattern, as
   in `filter_match`, and a node that does not match it, such as an answer, has no children. So the walk stops at the
   leaves without being told to. Counting the nodes shows that the walk finds all five:

   ```console
   $ constructo query --project=. -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).count()' quiz.values
   5;
   ```

   The walk gives the value itself first, then everything under its `yes`, then everything under its `no`: pre-order
   and depth first.

3. **`filter_match` keeps the answers.** This is the query to reach. The answers come in the order of the walk.

4. **`-r` gives plain text,** as in lesson 02b:

   ```console
   $ constructo query --project=. -r -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thing, .. }| thing)' quiz.values
   a dog
   a cabbage
   a pebble
   ```

5. **The same walk finds the questions.** Only the pattern of `filter_match` changes:

   ```console
   $ constructo query --project=. -r -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Question { text, .. }| text)' quiz.values
   Is it alive?
   Does it bark?
   ```

6. **A field that every node has needs no pattern.** Questions and answers both have `submitted`, so `map` can read it
   from any node. Piped into `sort` and `uniq`, it says who added how much:

   ```console
   $ constructo query --project=. -r -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).map(|n| n.submitted.by)' quiz.values | sort | uniq -c
         3 alex
         2 sam
   ```

7. **Patterns can look inside a node.** The answers that alex added:

   ```console
   $ constructo query --project=. -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thing, submitted: Submission { by: "alex", .. } }| thing)' quiz.values
   "a dog";
   "a pebble";
   ```

Then show two mistakes.

- **A misspelt field is found before the walk starts,** because the project gives the types. This is exit code 2, a
  mistake in the query:

  ```console
  $ constructo query --project=. -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thng, .. }| thng)' quiz.values
  ERROR: Answer has no field thng (<query>, line 1, col 81)
  ```

- **A walk that never ends is stopped.** A closure that gives back the node itself would walk for ever:

  ```console
  $ constructo query --project=. -e '#values.walk_match(|n| [n]).count()' quiz.values
  ERROR: This walk visited more than 76 values, which is 2 times the 38 nodes of the value that it started from; raise --walk-factor if the closure builds new values (quiz.values, line 2, col 1)
  ```

  Every walk has a budget, twice the size of the value that it starts from, and a walk that follows the tree never
  comes near it. This is the place to say so in one or two sentences, and no more.

## Ideas for exercises

- Find the text of every alternative question. They are not on the walk, since they are not children of a node, so
  the reader must spread them out with `flat_map`:

  ```console
  $ constructo query --project=. -r -e '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Question { alternatives, .. }| alternatives).flat_map(|a| a).map(|a| a.text)' quiz.values
  Is it an animal?
  ```

- Find the questions that were answered `yes` more often than `no`, through `tally`.
- Add a question to `quiz.values` in lesson 04's way, and see that the same queries find the new answers without any
  change.

## Decisions

- **The lesson has its own copies** of the four files of lesson 04's finished project, `constructo.toml`,
  `quiz.types`, `submissions.types` and `quiz.values`, in
  [04b-querying-recursive-data](../../teach/04b-querying-recursive-data/README.md), as lesson 02b has copies of the
  files of lesson 01. The commands run from that folder.
- **All seven steps are in the lesson,** with the alternatives and the tallies as things to try. The long queries are
  split over lines with `\`.

## Notes for the author

- These commands and their output were tried with `constructo` 0.3.0 on lesson 04's `quiz.values`.
- The lesson's copies of the quiz come from lesson 04's [quiz folder](../../teach/04-projects/quiz/README.md), as
  lesson 04a's do, so change the three together.
- Keep to `walk_match` and `filter_match`, with `map`, `flat_map`, `count` and `-r` from lesson 02b. Point the reader
  to the [query spec](../../specs/query-command.md) for the rest, and in particular for `--walk-factor`.
- Add `|n| [n.yes, n.no]` to "Catching mistakes" once the release after 0.3.0 is out, but not before: see the bug
  below. It is a good one to show, since it fails at the first answer and so explains why the closure's parameter is
  a pattern. With the fix it reports `ERROR: This record has no field yes (quiz.values, line 6, col 14)`, at the
  `Answer` of "a dog".
- **A bug found while writing this task, fixed on `main` in `1f90315` but in no release yet:** the error at a node of
  a walk named the query but gave the position of the node in the values file. In 0.3.0, `|n| [n.yes, n.no]`
  reports `ERROR: This record has no field yes (<query>, line 6, col 14)`, although the query is one line long. The
  same was true of any part of the input inside an array, record or constructor that the query built. The lesson is
  written for the released tool, so it cannot show the corrected message until the fix is released.
