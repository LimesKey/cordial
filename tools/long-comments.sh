#!/bin/sh
# Fail on 9 or more added comment lines in a row in Rust or C++. `//!` module
# headers do not count. Usage: tools/long-comments.sh [BASE] (default HEAD^1).
set -eu
diff=$(git diff -U0 --no-color "${1:-HEAD^1}" HEAD -- '*.rs' '*.cpp')
printf '%s\n' "$diff" | awk '
    /^\+\+\+ / { file = substr($0, 7); n = 0; next }
    /^@@/ { split($3, at, ","); line = substr(at[1], 2) + 0; n = 0; next }
    /^\+/ {
        if (substr($0, 2) ~ /^[ \t]*\/\/($|[^!])/) {
            if (++n == 9) {
                printf "::error file=%s,line=%d::9 or more comment lines in a row. Say what is true now and why, briefly; longer reasoning goes in docs/.\n", file, line - 8
                bad = 1
            }
        } else n = 0
        line++
    }
    END { exit bad }'
