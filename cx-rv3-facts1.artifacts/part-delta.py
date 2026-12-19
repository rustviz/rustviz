"""Check every replaced movement proof in witness-diff's JSONL."""
import sys, json, os
from pathlib import Path
from collections import defaultdict
from read import get
b=Path(os.environ["RUNDIR"])/"big"
tag,old,new=sys.argv[1:4]
changes=[json.loads(l) for l in (b/(tag+".jsonl")).open()]
by_file=defaultdict(list)
for r in changes:
    if r[1]=='-':
        by_file[r[0]].append(r)
num=0
for n,rows in sorted(by_file.items()):
    base,after=[get(b/p/(n+'.z'))['audit']['records'] for p in (old,new)]
    for r in rows:
        def original(q):
            return [q['body'],q['witness'],q['mark']]==[r[3],r[5],r[6]]
        x,=[q for q in base if original(q) and q["fact"]["kind"]==r[4] and q["explain"]==r[7]]
        y,=[q for q in after if original(q) and q["fact"]["kind"]=="PartTaken"]
        assert x["fact"]["kind"]=="Move"
        assert all(x[k]==y[k] for k in ["body","arm","cue","witness","mark"])
        assert x["fact"]["to"]=="Unspecified" and x["fact"]["source"]["id"]==y["fact"]["part"]["id"]
        print(n,x["body"],x["witness"],x["mark"],x["evidence"],y["evidence"],*sum(([q["explain"],q["brief"]]for q in [x,y]),[]),sep="\t")
        num+=1
print(num,len(by_file),file=sys.stderr)
