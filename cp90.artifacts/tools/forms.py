#!/usr/bin/env python3
"""forms.py DIR [LIMIT] : the forms of sentence on the pages that render.py drew into DIR, as sentence_forms.py counts them.
Prints the count, and each form in at most LIMIT (5) programs with its number and one text."""
import glob, json, os, re, sys
from collections import Counter, defaultdict
sys.path.insert(0, os.path.dirname(__file__)); from sentence_forms import shape, front
count, progs, ex = Counter(), defaultdict(set), {}
files = sorted(glob.glob(sys.argv[1] + "/*.txt")); limit = int(sys.argv[2]) if len(sys.argv) > 2 else 5
for f in files:
    mark = text = ""
    for l in open(f):
        if l.startswith("## "): mark = l[3:].split(" [")[0]
        elif l.startswith("trial: "): text = l[7:].rstrip()
        elif l.startswith("claims: "):
            for c in json.loads(l[8:]):
                form = " ".join(x for x in (front(c.get("when")) and f"[{front(c.get('when'))}]", shape(c["claim"])) if x) or "OtherPathBeside"
                count[form] += 1; progs[form].add(f); ex.setdefault(form, []).append((os.path.basename(f)[:-4], mark.split(":")[0], text))
total = sum(count.values())
print(f"{len(files)} programs, {total} claims, {len(count)} forms")
for n in (1, 2, 3, 5, 10):
    rare = [f for f in count if len(progs[f]) <= n]
    print(f"in at most {n} programs: {len(rare)} forms, {100 * sum(count[f] for f in rare) / total:.1f} % of the claims, in {len(set().union(*(progs[f] for f in rare), set()))} programs")
for f in sorted((f for f in count if len(progs[f]) <= limit), key=lambda f: re.sub(r"^\[.*?\] ", "", f)):
    p, m, t = ex[f][0]
    print(f"{len(progs[f])}p {count[f]:3} {f}\n        {p} {m} | {t[:230]}")
