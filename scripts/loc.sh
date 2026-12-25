#!/bin/sh
# Lines of code in each crate, without tests, comments and blank lines, against the
# crate's budget. Fails when a crate is over its budget, so the code stays small. The
# budgets are a little over what each crate needs: room for fixes, not for a new part.
# A test module (`#[cfg(test)]`) is taken to run to the end of its file, and files named
# tests.rs are tests.
set -eu
cd "$(dirname "$0")/.."

status=0
total=0
printf '%-8s %6s %7s\n' crate lines budget
while read -r crate budget; do
    dir="crates/$crate/src"
    [ -d "$dir" ] || continue
    lines=$(find "$dir" -name '*.rs' ! -name tests.rs | sort | xargs awk '
        FNR == 1 { test = 0 }
        /#\[cfg\(test\)\]/ { test = 1 }
        !test && !/^[ \t]*(\/\/|$)/ { n++ }
        END { print n + 0 }')
    total=$((total + lines))
    note=""
    if [ "$lines" -gt "$budget" ]; then
        note="  over by $((lines - budget))"
        status=1
    fi
    printf '%-8s %6d %7d%s\n' "$crate" "$lines" "$budget" "$note"
done <<'EOF'
core 1250
audio 1100
app 700
ui 6100
EOF
printf '%-8s %6d\n' total "$total"
exit "$status"
