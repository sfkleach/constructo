# State of play: walk_match and release 0.2.1

Written on 2026-12-10 so that the work can be picked up on another computer.

## Where things are

- **Branch:** `add/walk-match`, pushed. Local and remote are both at 0038f4f. The working tree is clean.
- **Pull request:** [#33](https://github.com/sfkleach/constructo/pull/33), open. It adds `walk_match` to the query
  language and is the release of 0.2.1. Both crates are at 0.2.1, and `CHANGELOG.md` has `v0.2.1 - 2026-12-09`.
- **Design:** decision 67,
  [a query walks a tree with walk_match and a factor on its size](../decisions/0067-a-query-walks-a-tree-with-walk-match-and-a-factor-on-its-size.md).
  The task is in `docs/tasks/done/2026-12-09-walk-match/`.
- **Tests:** `just test` passed on the last commit, with 675 unit tests and 1107/1107 functests.
- **Lesson 04a** (reads a quiz and plays it) is on `add/lesson04`, not on this branch. Its exercise "list every guess
  with a query" waits for 0.2.1 to be released.

## What the branch does

`walk_match(|Pattern| [children])` gives each input value and then everything under it, pre-order, depth first and
lazily. Two limits stop a runaway walk, both set by `--walk-factor=N` (default 2, at least 1):

1. A walk may visit at most N times the nodes of the input value it started from.
2. No child that the closure gives may have more than that many nodes. All the children of a value are checked before
   any is yielded.

A node is every value and every part of one. In a typed query it includes the default of an argument that is left out
of a tuple (`typed_nodes` in `src/query/eval.rs`). The typed check (`walk_closure` and `children` in
`src/query/typed_check.rs`) compares each child with the node's type when the types are known: array items by
`fits()`, each branch of an `if` or `match`, and an iterator by its element type. With no known type nothing checks it.

## Commits after the first review

| Commit | What |
|---|---|
| 74e1d1b | The size limit on each child, after Coderabbit showed `\|n\| [{ a: n, b: n }]` running out of memory |
| b29ad80 | Typed check of every shape of child (Copilot, Coderabbit) |
| 7d6b84c | Documentation corrections (Coderabbit) |
| b769c1c | Defaults of omitted tuple arguments count in the budget (Coderabbit) |
| 0038f4f | An error in a child is reported before `fits()` (Coderabbit) |

## Review threads

Replied to, and fixed in the commits above: everything Coderabbit raised except the one item below, and Copilot's
comments on the typed check (line 438, the `if`/`match` body, the iterator body). Coderabbit's four replies saying it
could not find 7d6b84c were written before it was pushed and should resolve on its next review.

**Still open**

- **Copilot, `eval.rs` near line 1286:** with no `--type`, children are not checked against the root's type. The
  decision now says nothing checks it, which answers the contract question, but the thread is not replied to.
- **Copilot, laziness:** the child iterator is collected, so `take(2)` still errors on a later bad child, as in
  `|n| [{ x: 1 }, {}].iter().map(|c| c.x)`. Not looked at.
- **Copilot, const references:** a const's nodes are counted by their written syntax, not as the pattern match
  expands them. Not looked at; related to `docs/tasks/todo/2026-10-21-const-reference-limits/`.
- **Coderabbit's note on the size thread:** `|n| [n, n]` holds a full-sized sibling at each depth. See below.

## The open problem: memory is quadratic for `|n| [n, n]`

Measured with the release build and a 6 GB cap, on `#values.walk_match(|n| [n, n]).count()` over an array of K zeroes.
Peak memory is about four times larger each time K doubles: 52 MB at K=500, 193 MB at 1000, 757 MB at 2000, 3.0 GB at
4000, and the 6 GB cap at 8000. The query always ends with the visit-count error, but only after about 2N levels each
holding N nodes. Neither limit bounds the total, since each child is exactly N nodes and the visits are within 2N.
Walks that pick out distinct parts of a tree are not affected.

Two ways forward, not yet chosen:

1. **A stop-gap in this PR:** count the nodes of every pending child on the walk's stack and fail past the same
   budget. This bounds memory at a few times the input, and it makes `[n, n]` fail at the first level for factors
   under 2. It would come with a test and a line in decision 67.
2. **The real fix:** a managed heap for the query language, with values shared rather than copied and limits on the
   storage, as a scripting language has. Decision 67 already calls the current limits a stop-gap for this. It would
   also let the node counting, the size check and the factor go.

## Things I noticed and did not change

- The refusal message for a child of the wrong generic type reads "a child that is Tree, and the values that it walks
  are Tree", which does not say what differs.
- The runtime `codec::found()` describes `Follow(123)` as just `Follow`.
- Typed-check messages of the form "this is a {}" would read "a a record" for a record argument.
- Line 55 of `docs/specs/query-command.md` says "The query is read and checked before any input", which has the
  timing problem that Coderabbit raised for the walk's typed check.
- `src/query/tests.rs` line 1102 and line 12 of the task document are 121 characters long, which was already so.
- `walk-match.query` in `syntax/examples/query/valid/` has an `// output:` line of 121 characters that must stay on
  one line.

## To release 0.2.1

When the PR is approved: move nothing further (the task is already in `done`), merge, then from an up-to-date `main`
run `just draft-release v0.2.1` and `just publish-release v0.2.1`. After the release, the exercise can be added to
lesson 04a on `add/lesson04`.

## Working notes for whoever picks this up

- No `Co-Authored-By` trailer on commits, and no "Generated with Claude Code" line on pull requests.
- Commit only when asked. The user pushes, and never force-push from here.
- Replies on review threads, and edits to the PR description, are posted only after the user has seen the draft.
- Do not use `git stash` in this repository.
