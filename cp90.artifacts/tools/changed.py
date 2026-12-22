#!/usr/bin/env python3
"""changed.py OLD_PAGES NEW_PAGES : which of the trial's texts changed, equal changes counted once."""
import sys, collections, re
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); sys.dont_write_bytecode = True
from view import marks
C = collections.defaultdict(list)
for f in sorted(Path(sys.argv[2]).glob("*.txt")):
    o = Path(sys.argv[1]) / f.name
    if not o.exists(): continue
    old = {m[0]: m[3] for m in marks(o)}
    for i, st, a, b in marks(f):
        if i in old and old[i] != b and ":fn" not in i: C[old[i], b].append(f"{f.stem} {i.split(':')[0]}")
for (o, n), w in sorted(C.items(), key=lambda x: -len(x[1])): print(f"{len(w)}x {w[0]}\n   - {o}\n   + {n}")
