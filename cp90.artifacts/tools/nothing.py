"""nothing.py OLD_PAGES NEW_PAGES : a table (tsv) of the marks that had a text and have none: program, mark, event, reason, the old text."""
import glob, os, re, sys
def texts(f):
    out, cur, ref = {}, None, {}
    for l in open(f, errors="replace"):
        if l.startswith("## "): cur = l[3:].split(" [")[0].strip()
        elif l.startswith("trial:"): out[cur] = l[6:].strip()
        elif l.startswith("refused\t"):
            c = l.rstrip("\n").split("\t"); ref.setdefault(c[1], []).append((c[3], c[4]))
    return out, ref
print("program\tmark\tevent\treason\told text")
for f in sorted(glob.glob(sys.argv[2] + "/*.txt")):
    o = os.path.join(sys.argv[1], os.path.basename(f))
    if not os.path.exists(o): continue
    old, _ = texts(o); new, ref = texts(f)
    for i, t in new.items():
        if t or not old.get(i): continue
        why = [r for r in ref.get(i, []) if not r[1].startswith("no text")] or ref.get(i) or [("", "nothing changes for the variable here (ways part or meet, its line says the same)")]
        print(os.path.basename(f)[:-4], i, why[0][0], why[0][1].replace("no text at all, []", "nothing changes for the variable here: ways part or meet"), old[i][:200], sep="\t")
