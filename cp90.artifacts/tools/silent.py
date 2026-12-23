"""silent.py ERRDIR : the marks without a text, by kind, from a drawing with RV3_ACCOUNT_WHY=1 KEEP_ERR=1."""
import sys, re, glob, collections
seen, c, ex = set(), collections.Counter(), collections.defaultdict(list)
for f in glob.glob(sys.argv[1] + "/*.err"):
    p = f.split("/")[-1][:-4]
    for l in open(f, errors="replace"):
        if not re.match(r"ACCOUNT silent [A-Z]\w+ Some|ACCOUNT silent (Line|Arrow|Dot|Call|Bracket)", l) or (p, l) in seen: continue
        seen.add((p, l))
        k = re.search(r"silent (\w+).*? Some\(\(ModelRow\((\d+)\)", l)
        if not k: continue
        lab, ev, wo, st = re.findall(r'label: "([^"]*)"', l), re.findall(r"role: (\w+)", l), l.split("without ")[-1].strip(), re.search(r"shows: (\w+)", l)
        key = (k[1], tuple(sorted(set(ev))), wo, st and st[1]); c[key] += 1; ex[key].append((p, lab[:2], int(k[2])))
for k, n in c.most_common(): print(n, k, ex[k][:5])
