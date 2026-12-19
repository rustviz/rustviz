"""Trace losses in the same-reader, same-rustc-operation comparison.
Retain the exact old sentence and the current words on both styles and
on every matching identifier. Separate the two questions of a missing
proof and the possibility that a student no longer sees that statement.
"""
import csv, json, gzip, os, runpy, sys
from pathlib import Path
from collections import Counter

B = Path(os.environ["RUNDIR"])/"big"
A = Path(__file__).parent
m = runpy.run_path(str(A/"order67-mir.py"))
tag, stem = sys.argv[1:]
cases = {}
with gzip.open(B/(stem+".jsonl.gz")) as source:
    for line in source:
        row = json.loads(line)
        file = row["program"]
        e = row["event"]
        for d in row["delta"]:
            c = d["before"]
            key = (file, e["body"], c["reason"], tuple(t["id"] for t in c["cites"]))
            cases.setdefault(key, []).append((e,c,d["now"]))
selection = B/(stem+"-nll.jsonl")
with selection.open("w") as out:
    for (name, owner, _, _), g in cases.items():
        for e, *_ in g:
            print(json.dumps(dict(file=name,body=owner,index=e["index"])),file=out)
if os.getenv("SELECT_DUMPS") == "1":
    sys.exit(0)


def text(seq):
    return " | ".join(seq)


counts = Counter()
with (B/(stem+"-evidence.tsv")).open("w") as out:
    tab = csv.writer(out, delimiter="\t", lineterminator="\n")
    tab.writerow(["group","program","body","index","kind","point","MIR","old rule","old IDs",
                  "Explain before","Brief before","Explain same ID","Brief same ID",
                  "same row column","both quotes still reachable"])
    for n, ((name,owner,why,targets), g) in enumerate(cases.items(),1):
        raw, code = m["fetch"](dict(file=name,body=owner),tag)
        for e, c, now in g:
            point = tuple(e["at"])
            loc = m["label"](point)
            same = [t for u in now for t in u["same_id"]]
            exact = all(u["exact_quotes"] for u in now)
            near = [t for u in now for t in u["same_line_column"]]
            for t in same + near:
                assert t["hit"] and t["text"]
            current = [text(t["text"][s] for t in same) for s in (0,1)]
            old = [text(x for t in c["cites"] for x in t["quotes"][s]) for s in (0,1)]
            other = text(t["id"]+" "+t["text"][1] for t in near)
            tab.writerow([n, name, owner, e["index"], e["k"], loc, code.code[point], why, text(targets),
                          *old, *current, other, int(exact)])
            counts["claims"] += 1
            counts["both quotes somewhere"] += int(exact)
            if any("once the let ends on L" in line for line in current):
                counts["timed binding on same ID"] += 1
            if "After the loop ends on " in current[1]:
                counts["loop exit on same ID"] += 1
print("groups",len(cases),"counts",dict(counts))
