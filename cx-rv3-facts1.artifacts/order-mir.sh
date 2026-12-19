#!/bin/bash
# Collect raw nll MIR for every remaining order diagnostic, not just tests.
set -euo pipefail
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
B="$RUNDIR/big"
output="$B/$2-order-mir"
mkdir -p "$output"
rustc -vV >"$output/toolchain"
python3 - "$B/$1" <<'PY' >"$output/inputs"
from pathlib import Path
import json,os,sys
r=Path(os.environ["RUNDIR"])
names=set()
for x in map(json.loads,open(sys.argv[1])):
    p=x["program"]
    if p.startswith("combos/"):
        f=r/"dirs/task/ref/combos/programs"/Path(p).name
    elif x['v'].startswith("examples-"):
        f=r/"big/examples"/Path(p).name
    elif x['v'].startswith("generated-"):
        f=r/"big/generated"/Path(p).name
    else:
        f=Path("rustviz-plugin/tests")/p
    assert f.exists() and f.suffix==".rs"
    names.add(f)
for f in sorted(names):print(f)
PY
while read -r file;do
    rustc --crate-type lib --edition 2024 --emit mir -Awarnings --out-dir "$output" \
        -Zdump-mir-dir="$output" '-Zdump-mir=renumber|nll' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$file"
done <"$output/inputs"
tar -C "$output" -czf "$output.tar.gz" --exclude='*.dot' .
wc -l "$output/inputs"
find "$output" -name '*.nll.0.mir' |wc -l
