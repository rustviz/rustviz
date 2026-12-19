#!/bin/bash
# From worktree, install first with install.sh <id>. Gate status is
# per command including any parallel differential runs.
set -euo pipefail
id=$1
export ROOT="$RUNDIR/$id-root"
shift
source "$PWD/cx-rv3-facts1.artifacts/gate-env.sh"
[[ $(command -v cargo-rv-plugin) == "$ROOT/bin/cargo-rv-plugin" ]]
[[ $(command -v rv-plugin-driver) == "$ROOT/bin/rv-plugin-driver" ]]
export RUST_TEST_THREADS="${GATE_THREADS:-5}" RV_TEST_WORKERS="${GATE_WORKERS:-9}" CARGO_NET_OFFLINE=true
unset RV_RENDER_BUDGET RV3_CLAIMS_SHARD RV3_RUSTC_EVENTS RV3_FACT_MAP
G="$B/$id-gates"
mkdir -p "$G"
sha256sum "$ROOT/bin/cargo-rv-plugin" "$ROOT/bin/rv-plugin-driver" >"$G/install.sha"
run_gate(){
  local gate_name="$1"
  shift
  echo "$(date -u) start $gate_name"
  printf '%q ' "$@" >"$G/$gate_name.command"
  printf '\n' >>"$G/$gate_name.command"
  local status=0
  "$@" >"$G/$gate_name.log" 2>&1 || status=$?
  echo "$(date -u) end $gate_name $status"
  echo "$status" >"$G/$gate_name.status"
  return "$status"
}
gate_status=0
for g in "$@"; do
 case "$g" in
 clippy)
    run_gate clippy cargo clippy -p rustviz-plugin --locked -- -A clippy::all -D clippy::disallowed_methods -D clippy::iter_over_hash_type -D unfulfilled_lint_expectations || gate_status=1;;
 units)
    run_gate units cargo test --locked -p rustviz-plugin --lib || gate_status=1;;
 pins)
    run_gate pins cargo test --locked -p rustviz-lib --test tooltip_v2 -- --nocapture || gate_status=1;;
 compile)
    # The integration harness includes parts of the text oracle by path,
    # outside the plugin crate and without rustc_private.
    run_gate compile env RV3_ORACLE=1 RV3_ISSUES_STRICT=1 cargo test --workspace --locked --no-run --no-fail-fast || gate_status=1;;
 budget)
    run_gate budget cargo test --locked -p rustviz-lib --test render_budget -- --nocapture || gate_status=1
    if grep -q 'budget skipped' "$G/budget.log"; then exit 3; fi;;
 workspace)
    run_gate workspace env RV3_ORACLE=1 RV3_ISSUES_STRICT=1 cargo test --workspace --locked --no-fail-fast || gate_status=1;;
 oracles|issues|oracles-off|issues-off)
    envargs=(RV3_ORACLE=1 RV3_ISSUES_STRICT=1)
    if [[ "$g" != *-off ]];then envargs+=(RV3_TOOLTIP_V2=1);fi
    if [[ "$g" == oracles* ]]; then
      run_gate "$g" env "${envargs[@]}" cargo test --locked -p rustviz-lib --test corpus oracle_holds -- --nocapture || gate_status=1
    else
      run_gate "$g" env "${envargs[@]}" cargo test --locked -p rustviz-lib --test rv3_issues -- --nocapture || gate_status=1
    fi;;
 shards)
    for half in 0 4; do
      pids=()
      for ((i=half;i<half+4;i++)); do
        run_gate "shard$i" env RV3_CLAIMS_SHARD="$i/8" cargo test --locked -p rustviz-plugin --lib facts::claims::tests::differential::corpus -- --exact --ignored --nocapture &
        pids+=($!)
      done
      for job in "${pids[@]}";do wait "$job" || gate_status=1;done
    done
    : >"$G/input-list"
    for ((i=0;i<8;i++));do
      grep -qE 'test result: ok\. 1 passed' "$G/shard$i.log" || gate_status=1
      grep '^input ' "$G/shard$i.log" >>"$G/input-list" || gate_status=1
    done
    sort "$G/input-list" >"$G/inputs"
    find "$PWD/rustviz-plugin/tests" -type f -name '*.rs' -printf 'input %p\n' | sort >"$G/expected"
    diff -u "$G/expected" "$G/inputs" >"$G/shards.diff" || gate_status=1;;
 *) echo "unknown gate $g"; exit 2;;
 esac
done
exit "$gate_status"
