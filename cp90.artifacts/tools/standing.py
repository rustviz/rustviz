#!/usr/bin/env python3
"""standing.py PAGES FINDS.tsv... : which of the readers' false and misleading sentences still stand on the page.
A row stands if a mark on its line still says its sentence (the parts between "…", in order). Heads of columns aren't in PAGES:
rows about them are counted apart. Rows whose program isn't drawn are counted apart too."""
import collections, csv, re, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); sys.dont_write_bytecode = True
from view import marks
pages = Path(sys.argv[1]); C = collections.Counter(); left = collections.defaultdict(set); kinds = collections.defaultdict(lambda: collections.defaultdict(list)); all_ = collections.defaultdict(set)
norm = lambda s: re.sub(r"\s+", " ", s.replace("'", "’").replace("\u2019", "’")).strip().lower()
for f in sys.argv[2:]:
    for x in csv.reader(open(f), delimiter="\t", quoting=csv.QUOTE_NONE):
        if len(x) < 9 or x[0] == "program" or x[5] not in ("false", "misleading"): continue
        name, line, var, what, said, verdict = x[:6]
        if "header" in line.lower() or "head" in what.lower() or "header" in x[8]: C[verdict, "about a head"] += 1; continue
        p = pages / (Path(name).stem + ".txt")
        if not p.exists(): C[verdict, "not drawn"] += 1; print("not drawn", name) if C[verdict, "not drawn"] < 4 else None; continue
        ls = {int(n) for n in re.findall(r"\d+", line)}
        parts = [norm(q).strip(" .") for q in re.split(r"…|\.\.\.| / ", said) if len(q.strip()) > 3]
        stands = False
        for i, st, a, b in marks(p):
            m = re.search(r"@L(\d+)(?:-(\d+))?", i)
            if not m: continue
            lo, hi = int(m[1]), int(m[2] or m[1]); t = norm(b); at = 0
            if ls and not any(lo <= l <= hi for l in ls): continue
            for q in parts:
                k = t.find(q, at)
                if k < 0: break
                at = k + len(q)
            else: stands = bool(parts)
            if stands: break
        all_[verdict].add(name)
        C[verdict, "stands" if stands else "gone"] += 1
        if stands: left[verdict].add(name); kinds[verdict][x[8]].append(f"{name} L{line} {var}: {said[:130]}")
for v in ("false", "misleading"):
    print(f"{v}: rows that stand {C[v,'stands']}, gone {C[v,'gone']}; programs {len(left[v])} of {len(all_[v])}; about a head {C[v,'about a head']}, not drawn {C[v,'not drawn']}")
    for k, r in sorted(kinds[v].items(), key=lambda z: -len(z[1])):
        print(f"  {len(r)} {k}"); [print("       ", q) for q in r[:3 if v == "false" else 1]]
