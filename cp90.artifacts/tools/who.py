#!/usr/bin/env python3
"""who.py PAGES : on every lent piece, the holders the text names against those the mark carries (drawn with RV3_ACCOUNT_WHO=1 KEEP_ERR=1)."""
import collections, json, re, sys
from pathlib import Path
C, X = collections.Counter(), collections.defaultdict(list)
for f in sorted(Path(sys.argv[1]).glob("*.txt")):
    e = f.with_suffix(".err")
    if not e.exists(): continue
    marks = collections.defaultdict(set)
    for l in e.read_text().splitlines():
        if l.startswith("WHO\t"):
            _, col, rows, shows, by = l.split("\t"); marks[(rows, frozenset(x for x in by.split("|") if x))].add(col)
    for b in f.read_text().split("## ")[1:]:
        L = b.split("\n"); m = re.match(r"(.*?)(?:@b\d+_p\d+)?(\.[\w.]+)?@L", L[0])
        if "line" not in L[0] or not any(x.startswith("claims: ") for x in L): continue
        claims = json.loads(next(x for x in L if x.startswith("claims: "))[8:]); by, perhaps = set(), set()
        for c in claims:
            k = c["claim"]; k = k.get("When", {}).get("claim", k) if "When" in k else k
            if "Borrowed" in k:
                k = k["Borrowed"]; by |= {n["text"] for v in k["by"].values() for n in v}
                for h in k["more"]: (perhaps if h["on"] == "Perhaps" else by).update(n["text"] for n in h["by"])
        else:
            pass
        if not any("Borrowed" in str(c) for c in claims): continue
        r = re.search(r"@L(\d+)-(\d+)", L[0])
        if not r: continue
        name = re.sub(r"@b\d+_p\d+", "", L[0].split("@L")[0])
        its = [h for (rows, h), cols in marks.items() if name.rstrip("₀₁₂₃₄₅₆₇₈₉") in cols and rows == f"{r[1]}-{r[2]}"]
        if not its: C["no such piece in the log"] += 1; continue
        root = lambda n: re.sub(r"^(\w+)[.\w]*", r"\1", n)
        mine = {root(n) for n in by} - {"the loop"}; may = {root(n) for n in perhaps}
        if any({root(n) for n in h} == mine | may for h in its): C["same"] += 1; continue
        h = {root(n) for n in min(its, key=lambda h: len({root(n) for n in h} ^ (mine | may)))}
        k = "text names more" if h < mine | may else "mark has more" if h > mine | may else "others"
        C[k] += 1; X[k].append(f"{f.stem} {L[0].split(':')[0]}: text {sorted(mine)} perhaps {sorted(may)} | mark {sorted(h)}")
print(dict(C))
for k, v in X.items(): print(f"\n### {len(v)} {k}"); print("\n".join("  " + x for x in v[:int(sys.argv[2]) if len(sys.argv) > 2 else 14]))
