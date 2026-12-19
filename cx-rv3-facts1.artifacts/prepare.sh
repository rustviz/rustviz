#!/bin/bash
# Run in the final source tree. The work area is separate from both
# source trees, including generated inputs, installs and temporary crates.
set -euo pipefail
: "${RUNDIR:?set RUNDIR to an absolute writable directory}"
[[ "$RUNDIR" = /* ]]
export A="$PWD/cx-rv3-facts1.artifacts" B="$RUNDIR/big" R="$RUNDIR"
export TMPDIR="$R/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
export PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$A"
export CARGO_NET_OFFLINE="${CARGO_NET_OFFLINE:-true}"
export JOBS="${JOBS:-6}"
mkdir -p "$B" "$TMPDIR"
unset RV3_TOOLTIP_V2 RV3_RUSTC_EVENTS RV3_CONTRACT RV3_FACT_MAP RV3_TOOLTIP_LOG
unset RV3_ISSUES_STRICT RV3_ORACLE RV3_CLAIMS_SHARD RV_RENDER_BUDGET
unset MAP INVENTORY GENERATED PINNED QUICK VIEWER STUDENTS
if ! test -d "$B/generated" && ! test -d "$B/examples" &&
        ! test -e "$R/dirs/task/ref/combos/programs"; then
    tar --extract --gzip --keep-old-files --file "$A/inputs.tar.gz" --directory "$R"
fi
(cd "$R" && sha256sum -c "$A/inputs.sha256") >"$B/inputs-check"
test "$(grep -c ': OK$' "$B/inputs-check")" -eq 3626
echo "Verified $(wc -l <"$B/inputs-check") external inputs"
python3 - <<'PY'
import os,sys
from pathlib import Path
sys.path.insert(0,'tools/progen')
import gen
programs=list((Path(os.environ['B'])/'generated').glob('*.rs'))
assert len(programs)==3222
for f in programs:
    index=int(f.stem.split('_')[1])
    assert 0<=index<3300 and f.stem==f"seed97001_{index:06d}"
    assert gen.generate(97001,index).render()==f.read_text(), f
print("Regenerated and matched",len(programs),"accepted sources from seed 97001")
PY
export BASE_SHA=894e054a2a5f60bde60e627982c9189f71c7ec98
git cat-file -e "$BASE_SHA^{commit}"
if ! test -d "$R/base-src";then
    mkdir "$R/base-src"
    git archive "$BASE_SHA" | tar -x -C "$R/base-src"
fi
test -f "$R/base-src/rustviz-plugin/Cargo.toml"
