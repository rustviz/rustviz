#!/usr/bin/env python3
"""borrows.py OLD NEW [N] : how the borrow sentences of dots, arrows and signs differ between two sets of pages (render.py's .txt), by shape."""
import collections, re, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); sys.dont_write_bytecode = True
from view import marks
old, new, n = Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 3
W = re.compile(r"borrow|keeps? (it|this)|points to the same|pattern matches|In the .* arms?, ", re.I)
cut = lambda t: [s for s in re.split(r"(?<=[.;]) (?=\S)", t.replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&")) if W.search(s)]
shape = lambda s: re.sub(r"\bL\d+\b", "L", re.sub(r"\b(?!(?:borrows?|immutably|mutably|until|returns|its|result|keeps?|this|borrow|and|the|for|loop|it|ends|can|longer|If|pattern|matches|In|arm|arms|behind|inside|value|what|points|to|same|as|now|still|It|isn’t|used|after|line|so|here|immutable|mutable|of|Neither|both|may|end|call|closure|caller|gets|back|reference|Indexing)\b)[\w:.!*]+", "·", s))
g = collections.defaultdict(list); same = 0
for f in sorted(new.glob("*.txt")):
    if not (old / f.name).exists(): continue
    A = {i: b for i, _, a, b in marks(old / f.name)}
    for i, _, a, b in marks(f):
        if re.search(r":(line|branch_line|bracket)", i) or i not in A: continue
        x, y = cut(A[i]), cut(b)
        if x == y: same += 1; continue
        gone, came = [s for s in x if s not in y], [s for s in y if s not in x]
        g[" / ".join(sorted({shape(s) for s in gone})) + "  =>  " + " / ".join(sorted({shape(s) for s in came}))].append((f.stem, i, " ".join(gone), " ".join(came)))
print(same, "marks with the same borrow sentences;", sum(map(len, g.values())), "differ, in", len(g), "shapes")
for k, xs in sorted(g.items(), key=lambda z: -len(z[1])):
    print(f"{len(xs):5} {k[:230]}")
    for a, i, x, y in xs[:n]: print("         ", a, i.split(":")[0], "|", x[:150], "=>", y[:170])
