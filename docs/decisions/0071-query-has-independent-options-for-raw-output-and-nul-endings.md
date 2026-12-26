# 0071 - `query` has independent options for raw output and NUL endings, 2026-12-26

## Issue

The output of `query` is Constructo text, with quotes, escapes and a `;` after each result. Tools such as `grep`, `sed`
and `xargs` want bare text, one item to a line or ended by NUL. `jq` answers this with `--raw-output` and
`--raw-output0`, and the second implies the first. This is a **Fork** over whether to do the same.

## Factors

- A result under `--compact` is one line, but by default a large one is spread over several, so a NUL ending is useful
  for Constructo values as well as for bare text.
- A bare date, time or regex cannot be told from a string by what reads it.
- Stripping quotes inside an array would make `["a, b"]` and `["a", "b"]` look alike.

## Decision

`-r`, `--raw-output` decides how a result is written, and `-0`, `--output0` what ends it. Neither implies the other.

`-r` drops the `;`, and writes a result that is itself a string, date, time or regex as its bare text. Nothing inside
another value is changed, and `Some("a")` is a constructor and not a string, so it is left as it is. Neither option
implies `--compact`, which stays a choice about layout, as it is in `jq`.

## Consequences

- The usual pipeline is written `-r0`, and `-0` does not mean what `jq --raw-output0` does.
- `-0` alone can separate values in their written form, which keeps what type each literal is.
- Under `-r` alone, a newline in a string, and a large array or record, take more than one line.
- A bare text that holds U+0000 cannot be written under `-r0`, and is an error.

## Options and Outcome

1. `-0` implies `-r`, as in `jq`.
2. The two are independent. **Chosen.**

## Pros and Cons of Options

### `-0` implies `-r`

- Pros: the usual pipeline needs one option, and `jq` users expect it.
- Cons: there is no way to end a result with NUL and keep the written form of a string, date, time or regex.

### Independent

- Pros: each option does one thing, and all four combinations are useful.
- Cons: one more letter to type, and a difference from `jq` to learn.
