set -eu
export VIEWER="$PWD/rustviz-lib/src/helpers.js"
if [[ "$2" = *-start || "$2" = *all0 || "$2" = *-base || "$2" = */start ]]; then
    VIEWER="$RUNDIR/base-src/rustviz-lib/src/helpers.js"
fi
exec bash "$PWD/cx-rv3-facts1.artifacts/face.sh" "$@" --viewer "$VIEWER" --strokes-only
