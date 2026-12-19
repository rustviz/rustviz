set -euo pipefail
base="$RUNDIR/base-src"
dest="$base/cx-rv3-facts1.artifacts"
mkdir -p "$dest"
cp cx-rv3-facts1.artifacts/{gate.sh,gate-env.sh} "$dest/"
cd "$base"
bash cx-rv3-facts1.artifacts/gate.sh base oracles-off issues-off oracles issues
