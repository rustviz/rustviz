set -eu
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
id=$1
tag=$2
n=0
JOBS=4 bash "$A/ledger.sh" "$id" "$tag" --filter '/book/' || n=$?
test -s "$B/$tag.stats" || { cat "$B/$tag.err"; exit 2; }
python3 "$A/ledger-stats.py" "$tag" "$id" >"$B/$tag-counts"
cat "$B/$tag-counts"
exit "$n"
