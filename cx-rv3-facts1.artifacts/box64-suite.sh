#!/bin/bash
set -euo pipefail
A="$PWD/cx-rv3-facts1.artifacts"
B="$RUNDIR/big"
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01 CARGO_NET_OFFLINE=true JOBS=2
tag=$1
export PINNED="$RUNDIR/$tag-root" INVENTORY=1 MAP=1 GENERATED="$B/box64-small"
mkdir -p "$GENERATED"
cp "$A"/box64/{partial,generic,same_name,shapes}.rs "$GENERATED/"
group="boxprobes-$tag"
python3 "$A/render.py" "$group" >"$B/$group.run"
test "$(grep -c ' ok ' "$B/$group.run")" = 4
bash "$A/hovers.sh" "$group"
python3 scripts/rv3_attachments.py "$B/$group" --combos "$RUNDIR/dirs/task/ref/combos/programs" \
 --generated "$GENERATED" --examples "$B/examples" --work "$B/box64-hir" --output "$B/$group.jsonl" \
 --jobs 2 >"$B/$group.stats"
python3 - "$group" <<'PY'
from observe_case import *
from rv3_box_layout import inspect
rb.args.generated=base/'box64-small'
rb.args.work=base/'box64-hir'
p=base/sys.argv[1]
for f in sorted(p.rglob("*.rs.z")):
    d=rb.Drawing(p,f)
    inspect(d)
    names=[(e[-1],e[-2])for e in d.hir["box_size"]]
    print(f.name,names,d.stats["nonzero Box payload"],d.stats["Box without size premise"],len(d.issues))
    assert names and not d.issues and d.stats["Box without size premise"]
    if f.name=="same_name.rs.z":
        assert names[0]==("b",0) and names[1][0]=="b" and names[1][1]>0 and d.stats["nonzero Box payload"]
    if f.name=="generic.rs.z":
        assert all(s=="unknown"for _,s in names)
PY
