#!/usr/bin/env python3
"""brief.py PAGE.txt [LINES]: only the trial's texts, equal texts of one line together."""
import sys, re
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); sys.dont_write_bytecode = True
from view import marks, line
for arg in sys.argv[1:]:
    f, _, r = arg.partition(":"); f = Path(f); want = None
    if r:
        want = set()
        for p in r.split(","):
            a, _, b = p.partition("-"); want |= set(range(int(a), int(b or a) + 1))
    src = [p for p in [*Path("rustviz-plugin/tests").rglob(f.stem + ".rs"), *Path("cp90.artifacts/programs").glob(f.stem + ".rs")]]
    lines = src[0].read_text().split("\n") if src else []
    ms = marks(f); print("=====", f.stem)
    for n in range(1, len(lines) + 1):
        if want and n not in want: continue
        print(f"{n:3} | {lines[n-1]}"); g = {}
        for i, st, a, b in ms:
            if line(i) == n:
                k = i.split("@L")[0] + ("|" + re.search(r"@(L[\d-]+)", i)[1] if ":line" in i or "bracket" in i or "branch_line" in i else "→" if ":arrow" in i else "")
                if ":fn" in i: continue
                g.setdefault(b or "-", []).append(k)
        for t, ks in g.items(): print("       ", ", ".join(dict.fromkeys(ks)), "::", t)
