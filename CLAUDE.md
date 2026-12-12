# constructo

Constructo is a data format that is inspired by Rust's `enum` syntax and grafted
onto JSON syntax. It is also influenced by the ideas in the [Monogram
format](https://github.com/monogram-project/monogram). 

The repository also provides `constructo`, an implementation of a command line
tool for checking the syntax and type-correctness of Constructo documents, as
well as a library for parsing and processing.

Its official repository is https://github.com/sfkleach/constructo. The project is
open-source under the MIT license.

## General Guidance

When providing technical assistance:

- **Be objective and critical**: Focus on technical correctness over agreeability
- **Challenge assumptions**: If code has clear technical flaws, point them out directly
- **Prioritize correctness**: Don't compromise on proper implementation to avoid disagreement
- **Think through implications**: Consider how users will actually use features in practice
- **Be direct about problems**: If something is wrong or will cause user confusion, say so clearly

The goal is to build robust, well-designed software, not to avoid technical disagreements.

## Specific Collaboration Rules

- Never run `sudo` commands without my consent and ensure that the fact it is a sudo
  command is clearly indicated.
- Do not create artefacts within the repository folder structure
- EXCEPT in folders starting with an underscore, such as  `_build/`.
- Tasks live in `docs/tasks/todo/` until work on them starts. Before starting work on a task, move its folder up to
  `docs/tasks/`, and when it is finished move it to `docs/tasks/done/`. Update any links to the task when moving it.
  A task is finished when its PR is ready to merge, not when the PR is opened: the work of answering the review belongs
  to the task, so the move to `docs/tasks/done/` is the last commit before the merge.
- Design decisions should be documents in the `docs/decisions/` folder using
  the established template. However you do not need to precisely follow the template.
- In some cases there were not multiple options considered so the pros-and-cons
  section may be omitted and we simply document the reasoning behind the decision.
- When working on the `main` branch, do not commit or push. Leave any work-in-progress
  as uncommitted changes and inform the user, who will decide whether to commit directly
  or move the work to a feature branch.
- At the end of each session, check every local feature branch for commits that are not
  on the forge (GitHub, GitLab or Codeberg), and remind me to push them. I do the pushing.
  Work can be picked up on another computer only if it has reached the forge, and the
  computer it was done on may be out of reach.

## Programming Guidelines

- `rm -rf` is only permitted in scripts where a segment of the path is a
  literal string that is visible in the script, so the scope of deletion is clearly
  bounded. For example `rm -rf _build/functest-fixtures` is acceptable;
  `rm -rf "$WORKDIR"` is not, because `$WORKDIR` could expand to anything.

- Comments should be proper sentences, with correct grammar and punctuation,
  including the use of capitalization and periods.
  - EXCEPT for comments that are simply single words or short phrases
    such as `// TODO: ...` or `// Deprecated` or bullet-points.
- Where defensive checks are added, include a comment explaining why they are
  appropriate (not necessary, since defensive checks are not necessary).

## Programming Style Guidelines

For projects we own, including this one, we adopt the following single, uniform, good practice for our own projects and work entirely cross-platform with no use of "smart" defaults (e.g. Git's autocrlf).

- I prefer LF to CRLF/CR line endings in source code files and documentation files.
- I prefer text files to use new-line (LF) as a terminator rather than a separator
  i.e. newlines at the end of non-empty files, including on Windows.
- And lines should not have trailing whitespace EXCEPT in Markdown files where
  trailing whitespace indicates a line break. In those cases, use a single space
  at the end of the line to indicate a line break.
- We use 120 as the maximum line-length and not 80 characters. The detailed guideline
  is that the length first-to-last non-whitespace character should be 80 characters
  and that an additional 40 characters of indentation is allowed.
- Indentation in source files should use spaces only, no tabs EXCEPT in Golang or
  Makefiles where tabs are effectively required.
- Use 4 spaces per indentation level
- EXCEPT when working in YAML/JSON files where 2 spaces per indentation level is more practical owning to higher nesting levels.
- EXCEPT when working with compilers/interpreters that require tabs for indentation, such as Golang and Makefiles. In those cases, use tabs for indentation.
- UTF-8 encoding should be used for all text files EXCEPT when working with compilers/interpreters that do not support UTF-8.

## Developer documentation guidelines

- Use Unix-style paths (forward slashes) in code and documentation, even on Windows.
- Use Markdown for documentation files wherever possible with the .md file extension.
