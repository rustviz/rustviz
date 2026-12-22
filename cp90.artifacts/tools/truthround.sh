#!/bin/sh
# truthround.sh DIR TAG LISTS...: build, draw, independent check, in one slot.
t=$(dirname "$0"); "$t/go.sh" "$1/x$2" rustviz-plugin/tests/book/c8_03_vec_get_match.rs || exit 1
"$t/truth.sh" "$@"
