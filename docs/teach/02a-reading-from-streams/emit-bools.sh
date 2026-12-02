#!/usr/bin/env bash
# Writes a never-ending stream of values of type `Bool?` to the standard output,
# one value per line, each terminated by a semi-colon. The values are chosen at
# random from `Some(true)`, `Some(false)` and `null`.
#
# Usage: ./emit-bools.sh [SECONDS]
#
# SECONDS is the pause between values and defaults to 1. It may be a fraction,
# such as 0.1, and 0 writes values as fast as the reader will take them. The
# script runs until it is interrupted with Ctrl-C or the reader goes away.
set -euo pipefail

interval="${1:-1}"
values=('Some(true)' 'Some(false)' 'null')

while true; do
    # The builtin printf writes each value straight to the pipe, so the reader
    # sees it as soon as it is written rather than when a buffer fills.
    printf '%s;\n' "${values[RANDOM % ${#values[@]}]}"
    sleep "$interval"
done
