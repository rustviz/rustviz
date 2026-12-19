"""Coverage delta between independent, occurrence-addressed ledgers."""
import os,sys,gzip,json
from pathlib import Path
from collections import Counter,defaultdict
B=Path(os.environ["RUNDIR"])/"big"
def rows(tag):
    total=Counter()
    with gzip.open(B/(tag+".ledger.gz")) as f:
        for doc in map(json.loads,f):
            total["programs"]+=1
            total["events"]+=len(doc["events"])
            total['claims']+=len(doc["claims"])
            total['citations']+=sum(len(r["cites"]) for r in doc["claims"].values())
            for ev in doc["events"]:
                total[ev["result"]]+=1
                total["links"]+=len(ev["links"])
    assert total["programs"]==2896 and total["events"]==553450
    print(tag,dict(total))
    stats=json.loads((B/(tag+".stats")).read_text())
    print(tag, "stated / missing",[(suite,x.get("stated",0),x.get("missing",0)) for suite,x in sorted(stats.items())])
    assert total["stated"]==sum(x.get("stated",0) for x in stats.values())
    assert total["missing"]==sum(x.get("missing",0) for x in stats.values())
    return total
for tag in sys.argv[1:]:
    rows(tag)
    file=B/(tag+"-keys.tsv")
    if file.exists():
        with file.open() as f:
            delta=Counter((q[0],q[1],q[2],q[6]) for q in (line.split("\t") for line in f))
        print(tag,"changed keys",sum(delta.values()))
        print("by kind",sorted(delta.items()))
