#!/usr/bin/env python3
"""newin.py OLD.tsv NEW.tsv [N] : marks contradicted only in NEW, by the reason's shape, N examples each; and how the undecided grew."""
import csv, collections, re, sys
rd = lambda p: list(csv.DictReader(open(p), delimiter="\t", quoting=csv.QUOTE_NONE)); key = lambda x: (x["program"], x["mark"])
A, B = rd(sys.argv[1]), rd(sys.argv[2]); n = int((sys.argv + ["", "", "", "4"])[3 if len(sys.argv) > 3 else -1])
old = {key(x) for x in A if x["verdict"] == "contradicted"}; new = [x for x in B if x["verdict"] == "contradicted" and key(x) not in old]
shape = lambda s: re.sub(r"L\d+(-\d+)?|\b[a-z_]\w*(\.\w+)*\b(?= (is|has|keeps|moved|may|owns))|`[^`]*`", "·", s)[:70]
g = collections.defaultdict(list); [g[x.get("kind", ""), shape(x["reason"])].append(x) for x in new]
print(len(new), "marks contradicted only in the new one")
for k, xs in sorted(g.items(), key=lambda z: -len(z[1])):
    print(f"{len(xs):4} {k[0]} | {k[1]}")
    for x in xs[:n]: print("        ", x["program"].split("/")[-1], x["mark"].split(":")[0], "|", x["sentence"][:110], "|", x["reason"][:150])
u = lambda r: collections.Counter(re.sub(r"L\d+|`[^`]*`|\d+", "·", x["reason"])[:80] for x in r if x["verdict"] == "undecided")
print("undecided, more than before:", *[f"\n   {c - u(A)[k]:5} {k}" for k, c in u(B).most_common(400) if c - u(A)[k] > 40][:12])
