"""Reconcile every hit in the frozen pre-change and the full-reading tests.
Every old contiguous-text alert must identify a real interior insertion.
"""
from read import *
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import re

B=Path(os.environ["B"])
tag=sys.argv[1]
def hits(suffix):return map(json.loads,open(B/(tag+'-centres-'+suffix+'.jsonl')))
def inspect(job):
    a,n=job
    assert a["file"]==n["file"]and a["total"]==n["total"]and not n["misses"]
    if not n["insertedCount"]:
        assert not a["misses"]
        return []
    path,=[q for prefix in ("","generated-","examples-") if(q:=B/(prefix+tag)/(n["file"]+".z")).is_file()]
    panel=ET.fromstring(get(path)["timeline_panel"])
    pairs=[]
    for parent in panel.iter():
        calls=[x for x in parent if "data-rv-before"in x.attrib]
        if not calls:continue
        for dot in parent:
            if dot.get("data-rv-kind")!="dot" or not dot.get("data-tooltip-text"):continue
            first=dot.get("data-rv-proofs","").partition(":")[0]
            if not first:continue
            circle=next(e for e in dot.iter() if e.tag.split("}")[-1]=="circle")
            for call in calls:
                if not all(dot.get(key)==call.get(key)for key in ("data-hash","data-rv-line","data-rv-var")):continue
                if not all(circle.get("c"+k)==call.get(k)for k in "xy"):continue
                ids=[v for v in call.get("data-rv-before").split() if v.isdigit()]
                if all(v==first for v in ids):continue
                skipped=all(call.get(k)in dot.get(k) for k in ("data-tooltip-text","data-tooltip-brief"))
                pairs.append(dict(file=a['file'],dot=dot.get("data-rv-id"),glyph=call.get("data-rv-id"),
                                  schedule=ids,first=first,already_present=skipped))
    assert n["insertedCount"]==len(pairs)
    assert Counter(x["dot"]for x in a["misses"])==Counter(x["dot"]for x in pairs if not x["already_present"]),(pairs,a)
    return pairs
if __name__=="__main__":
    rr=list(zip(hits('old'),hits('final'),strict=True))
    assert len(rr)==sum(len(files(prefix+tag))for prefix in ("","generated-","examples-"))
    counts=Counter(files=len(rr),dots=sum(n["total"]for a,n in rr))
    with ProcessPoolExecutor(3)as workers:
        for pairs in workers.map(inspect,rr,chunksize=6):
            counts['full equality']+=len(pairs)
            for p in pairs:
                counts['previously contained'if p["already_present"]else'contiguity alert']+=1
                print(json.dumps(p))
    print(dict(counts),file=sys.stderr)
