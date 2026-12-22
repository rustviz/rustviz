#!/usr/bin/env python3
"""rows.py COMPARE.tsv PAGES [all]: which of the readers' finds (version new) still stand on the page, by kind; then each one,
or with `all` also what stands there now."""
import csv, collections, html, re, sys
from pathlib import Path
R = [x for x in csv.DictReader(open(sys.argv[1]), delimiter="\t", quoting=csv.QUOTE_NONE) if x["version"] == "new"]
cache = {}
def page(p):
    if p not in cache:
        f = Path(sys.argv[2]) / (p.split("/")[-1] + ".txt")
        cache[p] = re.findall(r"^## (\S+)[^\n]*\ntoday: [^\n]*\ntrial: ?([^\n]*)$", html.unescape(f.read_text()), re.M) if f.exists() else None
    return cache[p]
def lines(s):
    out = set()
    for part in re.findall(r"\d+(?:-\d+)?", s):
        a, _, b = part.partition("-"); out |= set(range(int(a), int(b or a) + 1))
    return out
norm = lambda s: re.sub(r"\s+", " ", html.unescape(s)).strip().rstrip(".")
C, left, other = collections.Counter(), [], []
for x in R:
    pg = page(x["program"])
    if pg is None: C[x["verdict"], x["kind"], "no page"] += 1; continue
    L = lines(x["line"]); want = [norm(s) for s in re.split(r" / ", x["sentence"])]
    here = [(k, t) for k, t in pg if (m := re.search(r"@L(\d+)", k)) and int(m[1]) in L]
    # (A whole sentence: `to x` isn't `to x or y`.)
    hit = [(k, t) for k, t in here if any(re.search(re.escape(w) + r'(?=[.;]|$)(?!\.\w)', norm(t)) for w in want)]
    C[x["verdict"], x["kind"], "still" if hit else "gone"] += 1
    if hit: left.append((x, hit[0]))
    else:
        v = x["variable"].split(",")[0].strip(); other.append((x, list(dict.fromkeys(t for k, t in here if t and k.startswith(v)))[:3]))
kinds = collections.defaultdict(dict)
for (v, k, s), n in C.items(): kinds[v, k][s] = n
for (v, k), d in sorted(kinds.items(), key=lambda x: (x[0][0], -x[1].get("still", 0))): print(f"{v:12} {k:45} still {d.get('still',0):3} gone {d.get('gone',0):3} {'no page %d' % d['no page'] if 'no page' in d else ''}")
print()
for x, (k, t) in sorted(left, key=lambda y: (y[0]["verdict"], y[0]["kind"], y[0]["program"])): print("|".join([x["verdict"], x["kind"], x["program"], "L" + x["line"], x["variable"]]), "::", x["sentence"][:220], "## true:", x["true"][:200])
if len(sys.argv) > 3:
    print("\nNOW")
    for x, ts in other: print("|".join([x["verdict"], x["kind"], x["program"], "L" + x["line"], x["variable"]]), ":: was:", x["sentence"][:160], "## now:", " // ".join(t[:200] for t in ts))
