#!/bin/bash
# Additional V2 controls run on the installed driver, outside the 6,160-input total.
set -euo pipefail
id=${1:?name of the release installation before -root}
export A=${A:-$PWD/cx-rv3-facts1.artifacts}
B="$RUNDIR/big"
export TMPDIR="$RUNDIR/tmp" JOBS=2 PYTHONDONTWRITEBYTECODE=1
src="array-cases-$id"
run="array-replay-$id"
test ! -e "$B/$run"
mkdir "$B/$src"
cp rustviz-plugin/tests/scope_drop_review.rs "$B/$src/array69_all.rs"
cat >"$B/$src/array69_hole.rs" <<'RUST'
fn hole(a: [String; 16]) {
    let [front, _, rest @ ..] = a;
    drop(front);
    drop(rest);
}
RUST
python3 "$A/array69-probes.py" >"$B/$run-probes"
export PINNED="$RUNDIR/$id-root" RV3_CONTRACT=1 INVENTORY=1 MAP=1
test -x "$PINNED/bin/rv-plugin-driver"
GENERATED="$B/$src" python3 "$A/render.py" "$run" >"$B/$run.log"
test "$(grep -c ' ok ' "$B/$run.log")" = 2
unset PINNED RV3_CONTRACT INVENTORY MAP
bash "$A/hovers.sh" "$run"
STUDENTS="$B/$src" bash "$A/inspect.sh" "$run-att" "$B/$run"
python3 scripts/rv3_readback.py "$B/$run" --combos "$RUNDIR/dirs/task/ref/combos/programs" --examples "$B/examples" --generated "$B/$src" --work "$B/inspect" --view "$B" --out "$B/$run-face" --jobs 2 >"$B/$run-face.stats" 2>"$B/$run-face.err"
grep '"array pattern indices": 80' "$B/$run-face.stats"
grep '"array forbidden read": 2' "$B/$run-face.stats"
python3 "$A/array69-controls.py" "$run" "$src" >"$B/$run-controls" 2>"$B/$run-controls.err"
tail -1 "$B/$run-controls"
