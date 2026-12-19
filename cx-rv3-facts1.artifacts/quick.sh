#!/bin/bash
set -eu
# Run on an installed release before launching concurrent render/comparison jobs.
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
id=$1
bash "$A/gate.sh" "$id" budget >"$B/$id-budget-time"
GATE_THREADS=${GATE_THREADS:-4} bash "$A/gate.sh" "$id" compile clippy units pins >"$B/$id-light"
