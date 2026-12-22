#!/usr/bin/env python3
"""book.py PAGES_DIR FINDS.tsv... : for every misleading or false text the Book readers found: today's text, the better one, the trial's."""
import csv, sys, re
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); sys.dont_write_bytecode = True
from view import marks
d = Path(sys.argv[1]); seen = {}; n = 0
for f in sys.argv[2:]:
    for r in csv.DictReader(open(f), delimiter="\t", quoting=csv.QUOTE_NONE):
        kind = r.get("verdict") or r.get("judgement") or r.get("kind") or ""
        if not re.match(r"(false|misleading)", kind): continue
        prog = r.get("program") or r.get("page"); mark = r["mark"]; better = r.get("better text") or r.get("better") or ""
        if (prog, mark) in seen: continue
        seen[prog, mark] = 1; n += 1
        p = d / (prog + ".txt")
        key = lambda s: re.sub(r"@b\d+_p\d+", "", s).split(":")[0]
        got = [m for m in marks(p) if m[0] == mark] or [m for m in marks(p) if key(m[0]) == key(mark) and (":line" in m[0]) == (":line" in mark or mark.endswith("line"))] if p.exists() else []
        print(f"[{n}] {prog} {mark}\n   today : {got[0][2] if got else r.get('text','?')[:200]}\n   better: {better}\n   TRIAL : {got[0][3] if got else '?? no such mark'}")
