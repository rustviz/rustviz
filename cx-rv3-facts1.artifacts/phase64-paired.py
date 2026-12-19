"""Which changes require the chronology and size fix with the reader held fixed?
Replay all changed panels from release-counted suites, plus every program
with a coverage gain on an identical pair of panels. Detect losses too.
"""
from collections import Counter
import csv
import json
import sys
from observe_case import base,rb
from rv3_ledger import process
from links.evidence import records,citations

before,after,gains,marks = sys.argv[1:]
selected=set()
with (base/marks).open() as f:
    for r in csv.DictReader(f,delimiter="\t"):
        if r["suite"] in ("book","corpus","combos"):
            selected.add(r["program"])
gain=set()
for line in (base/(gains+"-keys.tsv")).read_text().splitlines():
    suite,left,right,name,b,i,*_=line.split("\t")
    assert (left,right)==("missing","stated")
    gain.add((name,int(b),int(i)))
names=selected|{k[0] for k in gain}
seen=set()
restored=set()
stats=Counter()
moves=Counter()
for b in records(gains):
    name=b["program"]
    if name not in names:
        continue
    seen.add(name)
    tag=base/before
    f=tag/(name+".z")
    a=json.loads(process((tag,f))[2])
    assert a["compiler"]==b["compiler"] and a["program"]==name
    if name not in selected:
        assert a["claims"]==b["claims"] and a["targets"]==b["targets"]
    else:
        fresh=json.loads(process((base/after,base/after/(name+".z")))[2])
        assert b==fresh,name
    for left,right in zip(a["events"],b["events"],strict=True):
        assert {k:v for k,v in left.items() if k not in ("links","result")}=={
                k:v for k,v in right.items() if k not in ("links","result")}
        stats["events"]+=1
        k=name,right["body"],right["index"]
        if left["result"]!=right["result"]:
            assert name in selected
            if right["result"]=="missing":
                stats["regression"]+=1
                print("LOST",k,right["at"],list(citations(a,left)))
            else:
                if k not in gain:
                    assert k==("rv3_owner_lines_1852.rs",16,16),k
                    assert left["result"]=="missing" and right["result"]=="stated"
                    print("Missing with size check on prior panel, restored with guarded wording",k,right["at"],[c["reason"]for c in citations(b,right)])
                    restored.add(k)
                    continue
                stats["needs product"]+=1
                moves[tuple(c["reason"] for c in citations(b,right))]+=1
        elif k in gain:
            assert left["result"]==right["result"]=="stated"
            stats["reader sufficient"]+=1
assert seen==names and len(restored)==1
print("selected",len(selected),"with gains on unchanged panels",len(names-selected),"of",len(seen))
print(gains,dict(stats),len(gain))
print(dict(moves))
assert stats["needs product"]+stats["reader sufficient"]==len(gain) and not stats["regression"]
