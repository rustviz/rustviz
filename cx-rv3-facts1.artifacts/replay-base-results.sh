#!/bin/bash
set -euo pipefail
for k in start examples-start generated-start;do
    VIEWER="$R/base-src/rustviz-lib/src/helpers.js" JOBS=4 bash "$A/hovers.sh" "$k" >"$B/$k.hit" 2>&1 || { tail -24 "$B/$k.hit"; exit 1; }
done
PINNED="$R/base-root" python3 "$A/render.py" off-start >"$B/off-start.run"
test "$(wc -l <"$B/off-start.run")" = 2896
test "$(grep -c ' ok ' "$B/off-start.run")" = 2894
grep ' fail ' "$B/off-start.run"
bash "$A/off.sh" base examples-start generated-start
# Keep the base handle for scripts that compare the last focused set.
for kind in "" hit- off-;do ln -s "${kind}examples-start" "$B/${kind}examples-base";done
bash "$A/base-gates.sh"
for c in oracles-off oracles issues-off issues;do
    grep -E "(oracle: [0-9]|test result:)" "$B/base-gates/$c.log"
done
