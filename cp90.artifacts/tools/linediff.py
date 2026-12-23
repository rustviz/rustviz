#!/usr/bin/env python3
"""linediff.py OLD NEW [N] : the pieces of lines whose text differs, by kind of change; N examples of each."""
import collections, re, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); sys.dont_write_bytecode = True
from view import marks
def fam(t):
    if not t: return "silent"
    for k, r in (("never runs", "never runs|doesn’t run"), ("skips", "This path|paths meet"), ("counted", "counts code that never"), ("unused", "isn’t used (any more|again)"), ("gone", "moved out|no value|has a value|is whole"), ("scope", "isn’t in scope"), ("lent", "borrowed (im)?mutably|keeps? this borrow|may still be borrowed"), ("ref", "reference|is a &"), ("borrows", "borrows|borrow ")):
        if re.search(r, t): return k
    return "plain"
C, X, n = collections.Counter(), collections.defaultdict(list), 0
for f in sorted(Path(sys.argv[2]).glob("*.txt")):
    o = Path(sys.argv[1]) / f.name
    if not o.exists(): continue
    old = {m[0]: m for m in marks(o)}
    for i, st, a, b in marks(f):
        if "line" not in i: continue
        n += 1
        if i in old and old[i][3] != b:
            x, y = fam(old[i][3]), fam(b); k = f"{x} -> {y}" if x != y else f"{x}, other words"
            if (f.stem, old[i][3], b) in X[k]: continue
            C[k] += 1; X[k].append((f.stem, old[i][3], b)); X[k, "at"] = X.get((k, "at"), []) + [f"{f.stem} {i.split(':')[0]} [{st}]"]
print(n, "pieces;", sum(C.values()), "different, each text once per program")
for k, v in C.most_common():
    print(f"\n### {v} {k}")
    for (p, a, b), at in list(zip(X[k], X[k, "at"]))[:int(sys.argv[3]) if len(sys.argv) > 3 else 3]: print(f"  {at}\n    - {a[:190]}\n    + {b[:190]}")
