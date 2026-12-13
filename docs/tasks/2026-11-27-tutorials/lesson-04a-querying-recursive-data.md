# Task: Lesson 04a, querying recursive data

In Lesson 04, we introduce a recursive data-type to represent the
well-known animal-mineral-vegetable game. 

```
// The quiz is a tree. Each question leads to another node for each reply, and
// the leaves are the answers that the quiz can guess.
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

// How many times a question has been answered each way.
enum Tally = Tally { answered_yes: Nat, answered_no: Nat };

// A question that someone has proposed in place of the one in the quiz.
enum Alternative = Alternative { text: String, submitted: Submission };

// Who added something, and when. Nothing here is about the quiz.
enum Submission = Submission { by: String, on: Date };
```

This allows us to demonstrate walk_match, to pick out all the answers ("thing")
in the tree, to pick out the questions and to pick out the alternatives. For
example:

```sh
constructo query --project=. -e \
  '#values.walk_match(|Question { yes, no, .. }| [yes, no]).filter_match(|Answer { thing, .. }| thing)' \
  quiz.values
```