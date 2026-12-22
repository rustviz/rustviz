#!/bin/sh
# go.sh OUT LIST...: build the plugin, then draw the programs with both texts. One build slot.
cd "$(dirname "$0")/../.." || exit 1
out=$1; shift
CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -p rustviz-plugin --message-format short 2>&1 | grep -E "error|account/|Finished" | head -${ERRS:-70}
[ -n "$CHECK" ] && exit 0
RV3_ACCOUNT=1 RV3_FACTS=1 python3 cp90.artifacts/tools/render.py "$out" "$@"
