#!/usr/bin/env python3
"""at.py DIR NAME[:FROM-TO] ... : the texts of already drawn pages (render.py's DIR), with their marks, by row. Draws nothing."""
import re, sys
from pathlib import Path
root = Path(__file__).resolve().parents[1]
src = {p.stem: p for p in list(root.rglob("*.rs")) + list(root.parent.glob("rustviz-plugin/tests/**/*.rs"))}
for a in sys.argv[2:]:
    n, _, r = a.partition(":"); lo, hi = (int(x) for x in (r + "-" + r).split("-")[:2]) if r else (1, 9999)
    print("=====", n); rows, cur = {}, None
    for l in (Path(sys.argv[1]) / (n + ".txt")).read_text().splitlines():
        if l.startswith("## ") and "@L" in l: cur = l[3:].split(" [")[0]
        elif l.startswith("trial: ") and cur: rows.setdefault(int(re.search(r"@L(\d+)", cur)[1]), []).append((cur, l[7:])); cur = None
    for i, code in enumerate(src[n].read_text().splitlines(), 1):
        if lo <= i <= hi:
            print(f"{i:3}| {code}")
            for m, t in rows.get(i, []): print(f"       {m}: {t}" if t else f"       {m}: -")
