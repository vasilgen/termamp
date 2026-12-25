#!/bin/sh
# Counts the lines of code in each crate, without tests, comments and blank lines, to see
# how the code grows. A test module (`#[cfg(test)]`) is taken to run to the end of its
# file, and files named tests.rs are tests.
set -eu
cd "$(dirname "$0")/.."

total=0
printf '%-8s %6s\n' crate lines
for dir in crates/*/src; do
    lines=$(find "$dir" -name '*.rs' ! -name tests.rs | sort | xargs awk '
        FNR == 1 { test = 0 }
        /#\[cfg\(test\)\]/ { test = 1 }
        !test && !/^[ \t]*(\/\/|$)/ { n++ }
        END { print n + 0 }')
    total=$((total + lines))
    printf '%-8s %6d\n' "$(basename "$(dirname "$dir")")" "$lines"
done
printf '%-8s %6d\n' total "$total"
