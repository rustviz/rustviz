#!/bin/bash
# From the checked-out candidate. Never reuse output across two revisions.
set -euo pipefail
test ! -e "$R/final-root"
bash "$A/install.sh" final
grep -F 'Compiling rustviz-plugin' "$B/final-install"
GATE_THREADS=1 bash "$A/gate.sh" final budget
grep -E 'render budget|test result:' "$B/final-gates/budget.log"
bash "$A/gate.sh" final compile clippy units pins
grep -c 'Executable' "$B/final-gates/compile.log"
for s in units pins;do grep "test result:" "$B/final-gates/$s.log";done
# Base plugin on the final tests. Keep every observed red and green.
status=0
PATH="$R/base-root/bin:$PATH" RUST_TEST_THREADS=4 cargo test --locked -p rustviz-lib --test tooltip_v2 >"$B/pins-on-base" 2>&1 || status=$?
[[ $status = 101 ]] && grep 'test result: FAILED' "$B/pins-on-base" || exit 1
for file in "$B/pins-on-base" "$B/final-gates/pins.log";do
    sed -nE 's/^test (.+) \.\.\. (ok|FAILED|ignored)$/\1/p' "$file" | sort >"$file.names"
done
test -s "$B/pins-on-base.names"
diff -u "$B/pins-on-base.names" "$B/final-gates/pins.log.names"
PREINSTALLED=1 bash "$A/preflight.sh" final
python3 "$A/face-counts.py" final-face |tee "$B/final-face.counts"
for suffix in limits.stats att.stats words.stats book;do cat "$B/final-$suffix";done
bash "$A/extra-check.sh" final final-root pass-extra review51 question-extra loops-extra method-extra stress57-extra jump-extra >"$B/extra-check-final.log"
cat "$B/extra-check-final.log"
GUARD_PAINT=1 BASE_FOCUSED=start bash "$A/default-diff.sh" final
cat "$B/final-off-diff.log"
tail -1 "$B/final-probes.log"
