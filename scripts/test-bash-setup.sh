#!/bin/bash
# Checks the lines that Term adds to bash's setup. Needs bash 4.4, so not the one that comes with macOS.
set -euo pipefail

cd "$(dirname "$0")/.."
output="$(printf 'PS1="<\\$?>"\n(exit 3)\necho "a;b 5%%"\n' \
    | TERM_PROGRAM=term HISTFILE= bash --noprofile --rcfile src/setup/term.bash -i 2>&1 | tr '\033\007' '^$')"
echo "$output"
for expected in '^]133;C;cmdline_url=(exit 3)$' '^]133;D;3$' '<3>' '^]133;C;cmdline_url=echo "a%3Bb 5%25"$' '^]133;D;0$'; do
    grep -qF "$expected" <<< "$output" || { echo "missing: $expected" >&2; exit 1; }
done
