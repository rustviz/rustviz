set -euo pipefail
export PINNED=$RUNDIR/$1-root TMPDIR=$RUNDIR/tmp
B=$RUNDIR/big
A=$PWD/cx-rv3-facts1.artifacts
shift
unset CARGO_TARGET_DIR RV3_TOOLTIP_LOG RV3_TOOLTIP_V2 RV3_RUSTC_EVENTS RV3_CONTRACT RV3_FACT_MAP INVENTORY MAP QUICK GENERATED
for item in "$@"; do
    unset GENERATED
    name=off-$item
    test ! -e "$B/$name"
    case "$item" in
        examples*) export GENERATED="$B/examples";;
        generated*) export GENERATED="$B/generated";;
    esac
    python3 "$A/render.py" "$name" >"$B/$name.run"
    if grep ' fail ' "$B/$name.run"; then exit 1;fi
    grep -c ' ok ' "$B/$name.run"
done
