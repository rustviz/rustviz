#!/usr/bin/env python3
"""regress.py OLD_PAGES NEW_PAGES PARTS OUTPREFIX : for readers, every program whose trial texts changed,
its source and only the changed texts ("NEW", with what stood there as "was"), split into PARTS files.
Equal changes of one program are shown once; a change that was already shown in three programs is left out."""
import collections, re, subprocess, sys
from pathlib import Path
here = Path(__file__).resolve().parent; root = here.parents[1]
old, new, parts, out = Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
lists = [l.strip() for f in sorted((root / "cp90.artifacts").glob("*.txt")) for l in f.read_text().splitlines() if l.strip().endswith(".rs")]
files = {}
for l in lists: files.setdefault(Path(l).stem, l)
names = [f.stem for f in sorted(new.glob("*.txt")) if (old / f.name).exists() and f.read_text() != (old / f.name).read_text() and f.stem in files]
# ONLY=names.txt / NOT=names.txt: a choice of programs.
import os
if os.environ.get("ONLY"): only = set(Path(os.environ["ONLY"]).read_text().split()); names = [n for n in names if n in only]
if os.environ.get("NOT"): no = set(Path(os.environ["NOT"]).read_text().split()); names = [n for n in names if n not in no]
def pages(d):
    r, name = collections.defaultdict(list), None
    for i in range(0, len(names), 60):
        t = subprocess.run([sys.executable, str(here / "read.py"), "trial", str(d), *[files[n] for n in names[i:i + 60]]], cwd=root, capture_output=True, text=True).stdout
        for l in t.splitlines():
            if l.startswith("===== "): name = l[6:].strip()
            else: r[name].append(l)
    return r
a, b = pages(old), pages(new)
src = re.compile(r"^ *(\d+)\|")
def blocks(ls):
    r, k = collections.OrderedDict(), None
    for l in ls:
        m = src.match(l)
        if m: k = m[1]; r[k] = (l, [])
        elif k and l.strip(): r[k][1].append(l.strip())
    return r
text = lambda l: re.sub(r"L\d+|\w+", lambda m: "L" if m[0][0] == "L" and m[0][1:].isdigit() else m[0], l.split(" :: ", 1)[-1])
shown, res = collections.Counter(), []
for n in names:
    x, y, o, any_ = blocks(a[n]), blocks(b[n]), [f"===== {n}"], False
    for k, (line, ms) in y.items():
        o.append(line); was = x.get(k, ("", []))[1]
        fresh = [m for m in ms if m not in was]; gone = [m for m in was if m not in ms]
        for m in dict.fromkeys(fresh):
            if shown[text(m)] >= 3: continue
            shown[text(m)] += 1; any_ = True; o.append("    NEW " + m)
            lab = m.split(" :: ")[0]
            for g in gone:
                if set(re.split(r"[ ,]+", g.split(" :: ")[0])) & set(re.split(r"[ ,]+", lab)): o.append("        was: " + g.split(" :: ", 1)[-1])
    if any_: res.append("\n".join(o))
print(len(names), "programs changed,", len(res), "to read,", sum(r.count("    NEW ") for r in res), "texts")
size, cur, k = sum(map(len, res)) / parts, 0, 1
buf = []
for r in res:
    buf.append(r); cur += len(r)
    if cur >= size * k and k < parts: Path(f"{out}-{k}.txt").write_text("\n".join(buf) + "\n"); buf = []; k += 1
Path(f"{out}-{k}.txt").write_text("\n".join(buf) + "\n")
