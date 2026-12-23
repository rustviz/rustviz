#!/usr/bin/env python3
"""truthcauses.py VERDICTS.tsv [N] : the truth check's list by cause: which of its rows are still contradicted, and what is contradicted now that wasn't there."""
import collections, csv, sys
from pathlib import Path
rd = lambda p: list(csv.DictReader(open(p), delimiter="\t", quoting=csv.QUOTE_NONE))
A = Path(__file__).resolve().parents[1] / "truthcheck"; n = int(sys.argv[2]) if len(sys.argv) > 2 else 2
stem = lambda s: s.split("/")[-1]
mark = lambda s: ":".join(s.split("#")[0].split(":")[:2])
all_ = rd(sys.argv[1]); now = [x for x in all_ if x["verdict"] == "contradicted"]; drawn = {stem(x["program"]) for x in all_}
at = collections.defaultdict(list)
for x in now: at[stem(x["program"]), mark(x["mark"])].append(x)
old = [x for x in rd(A / "contradictions.tsv") if stem(x["program"]) in drawn]
C, still, P = collections.Counter(), collections.defaultdict(list), collections.defaultdict(set)
known = set()
for x in old:
    k = stem(x["program"]), mark(x["mark"]); C[x["cause"]] += 1; known.add(k)
    if k in at: still[x["cause"]].append(x); P[x["cause"]].add(k[0])
print(f"listed rows here {len(old)}, still contradicted at the same mark {sum(map(len, still.values()))}; contradicted in all {len(now)} rows, {len({stem(x['program']) for x in now})} programs")
for c, k in C.most_common(): print(f"{len(still[c]):5} of {k:4} in {len(P[c]):3} programs  {c}")
new = [x for x in now if (stem(x["program"]), mark(x["mark"])) not in known]
print(f"\nnew marks: {len(new)} rows in {len({x['program'] for x in new})} programs"); G = collections.defaultdict(list)
for x in new: G[x["cause"] or x["kind"]].append(x)
for g, v in sorted(G.items(), key=lambda z: -len(z[1])):
    print(f"  {len(v)} {g}")
    for x in v[:n]: print("      ", stem(x["program"]), x["mark"].split("#")[0], "|", x["sentence"][:120], "|", x["reason"][:120])
