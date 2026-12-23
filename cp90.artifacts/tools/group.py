#!/usr/bin/env python3
"""group.py CAUSE... : the truth check on the programs of these causes only (words of the cause), and what is left of their rows."""
import csv, os, subprocess, sys, tempfile
from pathlib import Path
root = Path(__file__).resolve().parents[2]; os.chdir(root)
rd = lambda p: list(csv.DictReader(open(p), delimiter="\t", quoting=csv.QUOTE_NONE))
st = lambda s: s.split("/")[-1].removesuffix(".rs"); mk = lambda s: ":".join(s.split("#")[0].split(":")[:2])
rows = [x for x in rd("cp90.artifacts/truthcheck/contradictions.tsv") if any(w in x["cause"] for w in sys.argv[1:])]
want = {st(x["program"]) for x in rows}
files = [f for f in open("cp90.artifacts/truthcheck/programs.txt").read().split() if st(f) in want]
out = tempfile.mkdtemp(prefix="group-") + "/v.tsv"
env = dict(os.environ, PATH=f"{root}/target/debug:" + os.environ["PATH"])
r = subprocess.run([sys.executable, "scripts/text_truth.py", "--out", out, *files], env=env, capture_output=True, text=True)
if not Path(out).exists(): sys.exit(r.stderr[-2000:])
now = {}
for x in rd(out):
    if x["verdict"] == "contradicted": now.setdefault((st(x["program"]), mk(x["mark"])), []).append(x)
left = [x for x in rows if (st(x["program"]), mk(x["mark"])) in now]; seen = set()
print(f"{len(files)} programs; {len(left)} of {len(rows)} rows left; contradicted in all {sum(map(len, now.values()))}")
listed = {(st(x["program"]), mk(x["mark"])) for x in rows}
for (n, m), xs in sorted(now.items()):
    for x in xs:
        k = (n, x["sentence"], x["reason"])
        if k not in seen: seen.add(k); print(" ", "  " if (n, m) in listed else "+ ", n, m.split(":")[0], "|", x["sentence"][:120], "|", x["reason"][:130])
