#!/bin/bash
# Exercise both modes on every primary program gaining a receipt and
# both budget inputs. Require the complete panels byte for byte.
set -euo pipefail
export PINNED="$R/v62h-root" JOBS=3
unset RV3_TOOLTIP_V2 RV3_TOOLTIP_LOG RV3_CONTRACT RV3_FACT_MAP INVENTORY MAP QUICK GENERATED
awk -F '\t' '{print $4}' "$B"/b77{a,b}-keys.tsv >"$B/cp62-renders-list"
printf '%s\n' 'shapes/cr_p27_big.rs' 'shapes/v13_s39_big150.rs' >>"$B/cp62-renders-list"
sort -u "$B/cp62-renders-list" >"$B/cp62-renders-in"
mapfile -t targets <"$B/cp62-renders-in"
RV3_CONTRACT=1 INVENTORY=1 MAP=1 python3 "$A/render.py" cp62-full "${targets[@]}" >"$B/cp62-full.run"
python3 "$A/render.py" off-cp62-full "${targets[@]}" >"$B/off-cp62-full.run"
python3 - <<'PY'
from pathlib import Path
from collections import Counter
import json,zlib,os
B=Path(os.environ['B'])
names=(B/'cp62-renders-in').read_text().splitlines()
for flag in ('','off-'):
    x=B/(flag+'v62g')
    y=B/(flag+'cp62-full')
    reached=set()
    st=Counter()
    for path in sorted(y.rglob('*.rs.z')):
        rel=path.relative_to(y)
        reached.add(str(rel)[:-2])
        def read(p):
            return json.loads(zlib.decompress(p.read_bytes()))
        a,b=read(x/rel),read(path)
        for k in ('timeline_panel','code_panel'):
            assert a[k] and a[k]==b[k],(path,k)
            st[k]+=1
        if flag=='':
            for ext in ('.map','.rustc'):
                assert path.with_suffix(ext).read_bytes()==(x/rel).with_suffix(ext).read_bytes(),(path,ext)
                st[ext]+=1
        st['figures']+=1
        st['identical object']+=int(a==b)
    assert all(any(p in n for n in reached)for p in names)
    print(flag or 'v2',len(names),'requested',st)
PY
