#!/usr/bin/env python3
"""stats.py PAGES_DIR: length and silence of both texts, per kind of mark (gray lanes and logos left out)."""
import sys, re, collections
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); sys.dont_write_bytecode = True
from view import marks
C = collections.defaultdict(lambda: [0]*7); bad = collections.Counter(); left = 0
names = sys.argv[2:] 
for f in sorted(Path(sys.argv[1]).glob("*.txt")):
    if names and f.stem not in names: continue
    m = re.search(r"left_out_for_lack_of_a_name (\d+)", f.read_text()); left += int(m[1]) if m else 0
    for i, st, a, b in marks(f):
        if "_gray" in st or ":fn" in i: continue
        k = "line" if re.search(":(line|bracket|branch_line)", i) else "arrow/call" if re.search(":(arrow|call)", i) else "dot"
        c = C[k]; wa, wb = len(a.split()), len(b.split())
        c[0] += 1; c[1] += wa; c[2] += wb; c[3] += not a; c[4] += not b; c[5] += wa > 25; c[6] += wb > 25
        for w in ("reborrow", "checker", "direct use", "On this path", "initialized", "the comparison", "tracking"):
            bad["today", w] += w in a; bad["trial", w] += w in b
print("kind       marks  words/text today trial | silent today trial | over 25 words today trial")
for k, c in C.items(): print(f"{k:10} {c[0]:5}   {c[1]/max(1,c[0]-c[3]):5.1f} {c[2]/max(1,c[0]-c[4]):5.1f} | {c[3]:5} {c[4]:5} | {c[5]:5} {c[6]:5}")
print("left out for lack of a name:", left); print({f"{k[1]}": (bad["today", k[1]], bad["trial", k[1]]) for k in bad})
