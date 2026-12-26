# Task: Add --raw-output, --output0 to subcommand query

## Motivation

We often want to pipe the output of `constructo query ...` into a pipeline
of utilities such as `grep` or `sed`. These utilities want their input to 
appear as unquoted, unescaped text separated by newlines or NUL characters.

## Approach

By analogy with `jq` we adopt `-r,--raw-output` to suppress the terminating
semicolons _and_ strip strings of their quotes. Similarly we adopt `-0,--output0`
that separates the items using NUL (ASCII 0) characters.

Quote stripping applies to all string literals including dates, data-times, 
and regexs as well ordinary strings. Other items are not affected.

