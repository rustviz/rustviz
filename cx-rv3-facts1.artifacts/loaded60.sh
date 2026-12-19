#!/bin/bash
# Same budget test and limits. Run while doing the eight real differential
# shards, as on the integration host. Record the load and actual overlap.
set -euo pipefail
id=$1
out=$RUNDIR/big/$2
mkdir "$out"
export ROOT="$RUNDIR/$id-root"
source "$PWD/cx-rv3-facts1.artifacts/gate-env.sh"
unset RV_RENDER_BUDGET RV3_CLAIMS_SHARD RV3_RUSTC_EVENTS RV3_FACT_MAP
test "$(command -v cargo-rv-plugin)" = "$ROOT/bin/cargo-rv-plugin"
sha256sum "$ROOT"/bin/{cargo-rv-plugin,rv-plugin-driver} >"$out/install.sha"
stamp() {
    printf "%s %s %s\n" "$(date -u '+%FT%T')" "$1" "$(cat /proc/loadavg)" >>"$out/stamps"
}
run() {
    local name="$1"
    shift
    local rc=0
    printf '%q ' "$@" >"$out/$name.command"
    stamp "start-$name"
    "$@" >"$out/$name.log" 2>&1 || rc=$?
    echo "$rc" >"$out/$name.status"
    stamp "end-$name-$rc"
    return "$rc"
}
pids=()
for i in {0..7};do
    run shard$i env RV3_CLAIMS_SHARD="$i/8" cargo test --locked -p rustviz-plugin --lib facts::claims::tests::differential::corpus -- --exact --ignored --nocapture &
    pids+=($!)
done
rc=0
run budget cargo test --locked -p rustviz-lib --test render_budget -- --nocapture || rc=1
if grep -q 'budget skipped' "$out/budget.log";then rc=1;fi
grep -E 'render budget|test result:|quiet samples' "$out/budget.log" || rc=1
for pid in "${pids[@]}";do wait "$pid" || rc=1;done
: >"$out/input-list"
for i in {0..7};do
    grep -qE 'test result: ok\. 1 passed' "$out/shard$i.log" || rc=1
    grep '^input ' "$out/shard$i.log" >>"$out/input-list" || rc=1
done
sort "$out/input-list" >"$out/inputs"
find "$PWD/rustviz-plugin/tests" -type f -name '*.rs' -printf 'input %p\n' |sort >"$out/expected"
diff -u "$out/expected" "$out/inputs" >"$out/shards.diff" || rc=1
wc -l "$out/inputs"
cat "$out/stamps"
exit "$rc"
