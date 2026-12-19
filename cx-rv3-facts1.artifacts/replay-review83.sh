#!/bin/bash
# Keep the adversarial set distinct from the original measurements.
set -euo pipefail
export R="$RUNDIR" B="$RUNDIR/big" A="$PWD/cx-rv3-facts1.artifacts"
export JOBS=3 TMPDIR="$R/tmp" PYTHONDONTWRITEBYTECODE=1 CARGO_NET_OFFLINE=true
export RUSTUP_TOOLCHAIN=nightly-2026-05-01
tag=${1:-final}
suite="review83-$tag"
unset CARGO_TARGET_DIR RV3_TOOLTIP_V2 RV3_TOOLTIP_LOG RV3_CONTRACT INVENTORY MAP RV3_RUSTC_EVENTS RV3_FACT_MAP
python3 "$A/review83-probes.py" "$suite-probes" >"$B/$suite-probes.log"
tail -1 "$B/$suite-probes.log"
export GENERATED="$B/$suite-probes/cases"
for kind in start final; do
    if [[ $kind == start ]]; then export PINNED="$R/base-root"; else export PINNED="$R/$tag-root"; fi
    test -x "$PINNED/bin/rv-plugin-driver"
    for off in '' off-; do
        key="$off$suite-$kind"
        test ! -e "$B/$key"
        unset RV3_CONTRACT INVENTORY MAP
        if [[ -z $off ]]; then export RV3_CONTRACT=1 INVENTORY=1 MAP=1; fi
        python3 "$A/render.py" "$key" >"$B/$key.run"
        test "$(wc -l <"$B/$key.run")" = 88
        if [[ -z $off ]]; then
            test "$(grep -c ' ok ' "$B/$key.run")" = 88
        else
            test "$(grep -c ' ok ' "$B/$key.run")" = 87
            grep -x 'generated/macro.rs fail 101' "$B/$key.run"
        fi
    done
done
unset PINNED INVENTORY MAP RV3_CONTRACT GENERATED
python3 "$A/review83-draw.py" "$suite-start" "$suite-final" "off-$suite-start" \
    >"$B/$suite-draw.jsonl" 2>"$B/$suite-draw.log"
cat "$B/$suite-draw.log"
node scripts/rv3_transform.mjs "$B/$tag" >"$B/$suite-transform.jsonl" 2>"$B/$suite-transform.log"
tail -1 "$B/$suite-transform.log"
bash "$A/hovers.sh" "$suite-final" >"$B/$suite-hovers.log"
cat "$B/$suite-hovers.log"
status=0
STUDENTS="$B/$suite-probes/cases" bash "$A/inspect.sh" "$suite-att" "$B/$suite-final" || status=1
cat "$B/$suite-att.stats"
python3 scripts/rv3_readback.py "$B/$suite-final" --combos "$R/dirs/task/ref/combos/programs" \
    --examples "$B/examples" --generated "$B/$suite-probes/cases" --work "$B/inspect" --view "$B" \
    --out "$B/$suite-face" --jobs "$JOBS" >"$B/$suite-face.stats" 2>"$B/$suite-face.err" || status=1
wc -l "$B/$suite-att.jsonl" "$B/$suite-face."{unread,jsonl,err}
python3 "$A/review83-controls.py" "$suite-final" "$suite-probes/cases" "$tag" >"$B/$suite-controls"
tail -1 "$B/$suite-controls"
exit "$status"
