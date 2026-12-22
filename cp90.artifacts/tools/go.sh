#!/bin/sh
# go.sh OUT PROGRAM.rs...: build the plugin, then draw the programs with both texts. One build slot.
cd "$(dirname "$0")/../.." || exit 1
out=$1; shift
log=${TMPDIR:-/tmp}/go-build.log
if ! CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -p rustviz-plugin --message-format short >"$log" 2>&1; then
  grep -E "error|account/" "$log" | head -60; echo "NOT BUILT"; exit 1
fi
grep -E "account/|Finished" "$log" | head -20
RV3_ACCOUNT=1 RV3_FACTS=1 python3 cp90.artifacts/tools/render.py "$out" "$@"
