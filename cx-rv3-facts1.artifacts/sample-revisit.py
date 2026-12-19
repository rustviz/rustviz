"""Revisit the original draw. Work by occurrence, never file/line alone.

python3 sample-revisit.py b28 "$B/revisit28.jsonl" >"$B/revisit28.tsv"
The status field is automatic. A human must check the *old question*
separately, even on a row which the reader just matched.
"""
from collections import Counter
from pathlib import Path
import csv
import gzip
import json
import os
import sys

root=Path(__file__).resolve().parent
base=Path(os.environ["RUNDIR"])/"big"
source = sys.argv[3] if len(sys.argv) > 3 else "cp23"
draw=[s.split("\t") for s in (root/f"{source}-sample.tsv").read_text().splitlines()]
hand=[s.split(" ",3) for s in (root/f"{source}-hand.txt").read_text().splitlines()]
cases=list(map(json.loads,Path(sys.argv[2]).read_text().splitlines()))
assert len(draw)==len(hand)==len(cases)==200
keys={(name,int(lo),int(hi)):k for k,name,lo,hi,*_ in draw}
assert len(keys)==len(draw)
links={}
with gzip.open(base/(sys.argv[1]+".ledger.gz")) as f:
    for row in map(json.loads,f):
        for e in row["events"]:
            num=keys.get((row["program"],e["body"],e["index"]))
            if not num:
                continue
            assert num not in links
            rec=cases[int(num)-1]
            assert (rec["num"],rec["kind"],rec["line"],rec["raw"]["at"],rec["raw"]["place"])==(
                num,e["k"],e["line"],e["at"],e["place"])
            links[num]=(e["result"],sorted({row["claims"][k]["reason"] for k in e["links"]}))
assert len(links)==200
old={}
with (root/f"{source}-evidence.tsv").open() as f:
    for x in csv.DictReader(f,delimiter="\t"):
        old.setdefault(x["draw"],[]).append((x["mark"],x["Explain"],x["Brief"]))
writer=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
writer.writerow(["draw","old","automatic status","reason","file","body","index","line",
                 "question","prior pointer text still present","new or revised on row"])
counts=Counter()
for d,(num,label,ids,note),case in zip(draw,hand,cases,strict=True):
    assert num==d[0]==case["num"]
    result,reasons=links[num]
    counts[label,result]+=1
    current={(m["id"],*m["words"]) for m in case["marks"]}
    previous=old[num]
    retained=" ".join(str(s in current) if s[0] else "-" for s in previous)
    revised=[(m["target"],m["id"],m["words"]) for m in case["marks"] if m["line"]==case["line"]
             and (m["id"],*m["words"]) not in previous]
    writer.writerow([num,label,result,", ".join(reasons),*d[1:5],note,retained,
                     json.dumps(revised,ensure_ascii=False) if label=="S" else ""])
print(dict(sorted(counts.items())),file=sys.stderr)
