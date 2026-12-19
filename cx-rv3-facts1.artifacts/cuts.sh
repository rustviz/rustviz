set -eu
R=$RUNDIR
B=$R/big
export TMPDIR=$R/tmp
python3 scripts/rv3_cuts.py "$@" --combos "$R/dirs/task/ref/combos/programs" --examples "$B/examples" --generated "$B/generated" --work "$B/inspect" --jobs "$JOBS"
