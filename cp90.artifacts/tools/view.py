#!/usr/bin/env python3
"""view.py PAGE.txt [LINES] : the program with today's and the trial's texts by line. LINES like 4,7-9."""
import re, sys
from pathlib import Path
def marks(f):
    out = []
    for b in Path(f).read_text().split("## ")[1:]:
        l = b.split("\n")
        if l[0] == "summary": continue
        m = re.match(r"(.*) \[(.*)\]$", l[0])
        out.append((m[1], m[2], l[1][7:], l[2][7:]))
    return out
def line(i):
    m = re.search(r"@L(\d+)(?:-(\d+))?", i); return int(m[1]) if m else 0
if __name__ == "__main__":
    f = Path(sys.argv[1]); want = None
    if len(sys.argv) > 2:
        want = set()
        for p in sys.argv[2].split(","):
            a, _, b = p.partition("-"); want |= set(range(int(a), int(b or a) + 1))
    src = [p for p in [*Path("rustviz-plugin/tests").rglob(f.stem + ".rs"), *Path("cp90.artifacts/programs").glob(f.stem + ".rs")]]
    lines = src[0].read_text().split("\n") if src else []
    ms = marks(f)
    for n in range(1, len(lines) + 1):
        if want and n not in want: continue
        print(f"{n:3} | {lines[n-1]}")
        for i, st, a, b in ms:
            if line(i) == n and (a or b): print(f"      {i}\n        T {a}\n        N {b}")
