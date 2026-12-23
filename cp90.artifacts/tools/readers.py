#!/usr/bin/env python3
"""readers.py PAGES TABLE.tsv...: which sentences the readers called false, misleading or
without their term still stand on the pages (same program, a mark on that line, same words)."""
import csv, glob, re, sys
from pathlib import Path
pages = Path(sys.argv[1])
norm = lambda s: re.sub(r"\s+", " ", s.replace("'", "’").replace("[...]", "").strip().rstrip(".")).lower()
stands = gone = 0
for f in sys.argv[2:]:
    for r in csv.DictReader(open(f), delimiter="\t", quoting=csv.QUOTE_NONE):
        v = r.get("version") or ""
        if v and v not in ("FREEZE 3", "FREEZE 4", "new"): continue
        name = r["program"].split("/")[-1]; p = pages / (name + ".txt")
        if not p.exists(): print("NOPAGE", name); continue
        first = int(re.match(r"\d+", r["line"] or "0")[0] if re.match(r"\d+", r["line"] or "") else 0)
        here = False
        blocks = re.split(r"^## ", p.read_text(), flags=re.M)[1:]
        for b in blocks:
            head = b.split("\n", 1)[0]; m = re.search(r"@L(\d+)", head)
            t = re.search(r"^trial: (.*)$", b, re.M)
            if not t or not m: continue
            text = norm(t[1])
            parts = [norm(x) for x in re.split(r"(?<=\.) ", r["sentence"]) if len(x) > 8]
            rows = [int(x) for x in re.findall(r"\d+", r["line"] or "")]
            # (The mark begins on the line, and the words stand without a condition they didn't have.)
            starts = [int(x) for x in re.findall(r"(\d+)(?:-\d+)?", r["line"] or "")]
            said = lambda x: re.search(r"(^|\. )" + re.escape(x), text)
            if (not starts or int(m[1]) in starts) and parts and all(said(x) for x in parts): here = True
        kind = r.get("kind") or ""; verdict = r.get("verdict") or r.get("false or misleading") or ""
        if here: stands += 1; print("\t".join([verdict, name, r["line"], r["variable"], r["sentence"][:140], kind]))
        else: gone += 1
print(f"stands {stands}, gone {gone}", file=sys.stderr)
