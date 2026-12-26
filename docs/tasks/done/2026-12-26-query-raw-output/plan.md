# Plan: `--raw-output` and `--output0` for `query`

This implements [the task](query-raw-output.md).

## Behaviour

The task settles that `-r`, `--raw-output` drops the `;` after each result, and writes a string, date, time or regex as
its bare text. `-0`, `--output0` ends each result with a NUL character. The rest of the behaviour was [settled](#settled)
while planning.

| Result                                   | Default                 | With `-r`             |
|------------------------------------------|-------------------------|-----------------------|
| `"a\tb"`                                 | `"a\tb";`               | `a`, a real tab, `b`  |
| `Date@"2026-12-26"`                      | `Date@"2026-12-26";`    | `2026-12-26`          |
| `Regex@r"[0-9]+"`                        | `Regex@r"[0-9]+";`      | `[0-9]+`              |
| `42`, `Quit`                             | `42;`, `Quit;`          | `42`, `Quit`          |
| `["a", "b"]`                             | `["a", "b"];`           | `["a", "b"]`          |
| `Some("a")`                              | `Some("a");`            | `Some("a")`           |

- The two options are independent: `-r` decides how a result is written, and `-0` what ends it.
- Each result ends with a newline, or with NUL under `-0`, which takes the place of the newline only. So `-0` alone
  writes `"a";` and then NUL, and `-r -0`, or `-r0`, writes `a` and then NUL. The NUL follows the last result too, as
  `find -print0` does.
- A large array or record is still spread over lines under `-r`, as agreed. `--compact` puts it on one line.
- Under `-r`, a newline inside a string is written as it is. Adding `-0` keeps the results apart.
- Under `-r -0`, a bare result that holds U+0000 is an error, with exit code 1, since it would be read as two results.
  The results before it have been written. Without `-r`, U+0000 is written as the escape `\u0000`, so it does no harm.
- Dates and times are written as their text: as they were spelt if they are unchanged from the input, and in the
  canonical form if the query made them, as the query spec already says of new values.
- Both options work for typed and untyped queries.
- `-c` is a short form of `--compact`, for both `query` and `convert`.

## Implementation

Only the writing of results changes. The query language, the evaluator and the runtime crate are untouched.

1. **Options.** Add `raw_output` (`-r`) and `output0` (`-0`) to `Command::Query` in [main.rs](../../../src/main.rs).
   Also give the existing `--compact` of `query` and of `convert` the short form
   `-c`, as `jq` has. None of these letters is taken.
2. **One writer.** `query_files` and `query_typed_files` each call `render(value, compact)`. Replace the `compact`
   argument of both with an `Output { compact, raw, nul }`, which has a method that writes one result. For a raw result
   of kind `Str`, `Date`, `TimeOfDay`, `DateTime`, `OffsetDateTime` or `Regex` it writes the text. Otherwise it writes
   what `render` gives, without its closing `;` and newline. Without `raw`, it writes what `render` gives, without its
   newline. Then it writes the terminator.
3. **The NUL error.** The writer is called where only an `io::Error` can be returned. Give it an error that
   holds a type of its own, `HoldsNul`, and have both callers report that as `ERROR: A result holds U+0000, which --raw-output cannot write with --output0`,
   with exit code 1, rather than as a failure to write the output.

## Tests

- Unit tests that `-c` is read as `--compact` by `query` and by `convert`, and that `query -rc0` is read as all three.
- Unit tests of the writer in `main.rs`: each row of the table, each kind of literal, the four combinations of
  `-r` and `-0`, and U+0000 under each.
- Functional tests in [functest.sh](../../../tests/functest.sh), for an untyped and a typed query. The `expect_query`
  helper joins lines with spaces and a shell variable cannot hold NUL, so the `-0` tests need a helper that turns NUL
  into a visible character with `tr '\0' '|'`.
- One functional test that pipes `-r0` into `xargs -0`, with a string that holds a space and a newline.

## Documentation

- [query-command.md](../../specs/query-command.md): the two usage lines, which gain `-c`, `-r` and `-0`, the Output section and exit code 1.
- [convert-command.md](../../specs/convert-command.md): `-c` wherever the usage gives `--compact`.
- [exit-codes.md](../../specs/exit-codes.md): the U+0000 error.
- `CHANGELOG.md`: an entry under Added, which includes `-c`.
- Decision 71, recording what raw output does and does not strip, and why.

## Steps

1. The options, including `-c`, the writer and its unit tests.
2. The functional tests.
3. The documentation.

## Settled

- `-r` does not imply `--compact`. A large result stays spread over lines, as in `jq`.
- `-0` does not imply `-r`, unlike `jq --raw-output0`, so that NUL can separate values in their written form.
- Only a result that is itself a literal is written bare. Strings inside arrays and records keep their quotes.
- `Some("a")` is left as it is, since it is a constructor. `.unwrap_or("")` in the query gives the plain string.
