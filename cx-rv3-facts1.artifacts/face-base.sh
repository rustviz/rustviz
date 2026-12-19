set -eu
export VIEWER="$RUNDIR/base-src/rustviz-lib/src/helpers.js"
exec bash "$PWD/cx-rv3-facts1.artifacts/face.sh" "$@" --viewer "$VIEWER"
