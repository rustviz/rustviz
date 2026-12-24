#!/usr/bin/env python3
"""reasons.py DIR... : the arrows of drawn programs (fast.py's folders) by their one reason: how many, how many without one, by kind and
ends; and which claims stand on them today. EX=1: two examples of each pair. Draws nothing; a program in several folders counts once."""
import json, os, re, sys
from collections import Counter, defaultdict
from pathlib import Path
files = {}
for d in sys.argv[1:]:
    for f in Path(d).glob("*.txt"): files.setdefault(f.stem, f)
kinds, ends, said, ex, several, none = Counter(), Counter(), Counter(), defaultdict(list), Counter(), []
def end(x, first):
    x = re.sub(r"#\d+$", "", x)
    return {"return": "Returned", "caller": "Caller"}.get(x) or None
n = 0
for name, f in sorted(files.items()):
    cur = text = why = None
    def done(claims):
        global n
        if why is None: return
        n += 1
        if len(why) != 1: none.append(f"{name} {cur}: {len(why)}"); return
        r = why[0]; k = r if isinstance(r, str) else next(iter(r)); v = {} if isinstance(r, str) else r[k]
        full = k + ("" if "copied" not in v else " copied" if v["copied"] else " moved") + ("" if "mutable" not in v else " mut" if v["mutable"] else " shared") + (" arrives" if v.get("arrives") else "") + (" early" if v.get("early") else "")
        kinds[full] += 1
        each = v.get("each")
        if each == [] and not v.get("early"): none.append(f"{name} {cur}: {full}, nothing in it")
        if each and len(each) > 1: several[full] += 1
        if each and k in ("Lent", "Back"): ends[f"{full}: " + ("no loan of rustc's" if any(e["loan"] is None for e in each) else "a loan")] += 1
        if each and k in ("Goes", "Arrives"): ends[f"{full}: " + ("a part" if any(e["part"] for e in each) else "whole")] += 1
        c = "+".join(sorted({next(iter(s["claim"])) if isinstance(s["claim"], dict) else s["claim"] for s in claims})) or "NOTHING"
        said[(full, c)] += 1
        if len(ex[(full, c)]) < 2: ex[(full, c)].append(f"{name} {cur}: {text}")
    for l in f.read_text().splitlines() + ["## end"]:
        if l.startswith("## "): 
            if cur: done(claims)
            cur, text, why, claims = l[3:].split(" [")[0], "", None, []
        elif l.startswith("trial: "): text = l[7:]
        elif l.startswith("why: "): why = json.loads(l[5:])
        elif l.startswith("claims: "): claims = json.loads(l[8:])
print(f"{len(files)} programs, {n} arrows, {len(none)} without exactly one reason"); print(*none[:20], sep="\n")
print("\nby reason"); [print(f"{c:6} {k}   (several places: {several[k]})") for k, c in kinds.most_common()]
print("\nparts, loans"); [print(f"{c:6} {k}") for k, c in ends.most_common()]
print("\nwhat they say today")
for (k, c), m in sorted(said.items(), key=lambda x: (x[0][0], -x[1])):
    print(f"{m:6} {k:22} {c}"); [print("          ", e[:230]) for e in ex[(k, c)] if os.environ.get("EX")]
