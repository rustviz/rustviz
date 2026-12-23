"""How often each kind of claim is on the pages, on which marks, with one example.  kinds.py PAGES…"""
import collections, json, re, sys, glob
n, on, ex, progs = collections.Counter(), collections.defaultdict(collections.Counter), {}, collections.defaultdict(set)
for d in sys.argv[1:]:
    for f in glob.glob(d + "/*.txt"):
        cur, trial = None, ""
        for l in open(f, errors="replace"):
            if l.startswith("## "): cur = l[3:].split(" [")[0].strip()
            elif l.startswith("trial: "): trial = l[7:].strip()
            elif l.startswith("claims: "):
                k = (re.search(r"@L[\d-]+:(\w+)", cur or "") or [0, "head"])[1]
                parts = re.split(r"(?<=\.) (?=[^a-z])", trial)
                for i, s in enumerate(json.loads(l[8:])):
                    c = s["claim"]; may = ""
                    while True:
                        t = c if isinstance(c, str) else next(iter(c))
                        if t in ("May",): may = "may "; c = c[t]; continue
                        if t in ("FromLine", "When"): c = c[t]["claim"]; continue
                        break
                    n[t] += 1; on[t][k] += 1; progs[t].add(f)
                    if t not in ex or len(ex[t]) > 150: ex[t] = parts[i] if len(parts) == len(json.loads(l[8:])) else ex.get(t, trial[:200])
for t, c in n.most_common(): print(f"{c:6} {len(progs[t]):4}  {t:22} {dict(on[t].most_common(3))}  | {ex[t][:150]}")
print(len(n), "kinds", sum(n.values()))
