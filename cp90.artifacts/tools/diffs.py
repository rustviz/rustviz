#!/usr/bin/env python3
"""diffs.py OLD_DIR NEW_DIR [N] : the texts that differ between two folders of drawn pages, each once, N at most."""
import difflib, glob, os, sys
seen, pages = [], 0
for f in sorted(glob.glob(sys.argv[2] + "/*.txt")):
    a = os.path.join(sys.argv[1], os.path.basename(f))
    if not os.path.exists(a): continue
    x, y = ([l for l in open(p).read().splitlines() if l.startswith("trial: ")] for p in (a, f))
    d = [l[0] + l[8:] for l in difflib.unified_diff(x, y, n=0, lineterm="") if l[:2] in ("-t", "+t")]
    if d: pages += 1; seen.append((os.path.basename(f)[:-4], d))
print(pages, "pages differ,", sum(len(d) for _, d in seen), "lines")
n = int(sys.argv[3]) if len(sys.argv) > 3 else 40
for name, d in seen:
    for l in dict.fromkeys(d):
        if n > 0: print(f"{name[:28]:28} {l[:260]}"); n -= 1
