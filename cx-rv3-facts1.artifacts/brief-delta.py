"""Check exactly which duplicated captions the browser no longer repeats.

Inputs are the very same serialized panels. Each omitted sentence needs
a Related link to the original loan or its activation on the dot,
when stated its end, and the longer sentence in the final hover.
"""
from read import *
import csv,re,hashlib,multiprocessing
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ["RUNDIR"])/"big"
split=re.compile(r"(?<=\.)\s+|\n+")
def digest(x):return hashlib.sha256(x).hexdigest()

def evidence(d,s,retained):
    records=d["audit"]["records"]
    assert s.endswith(".")
    for q in records:
        related=(q["fact"].get("label")or{}).get("Related")
        if not related or q["brief"]!=s:
            continue
        k=related["original"]
        r=records[k]
        if r["body"]!=q["body"] or r["witness"]!=q["witness"]:
            continue
        if r["fact"]["kind"]!="Activate" or not (r["phrase"]or{}).get("Action"):
            continue
        loan=r["fact"]["loan"]
        if not (loan.get("needs_mut") and loan["kind"]=="Mutable" and loan.get("index") is not None):
            continue
        ending=r["phrase"]["Action"]["ending"]
        long=(s[:-1]+" (requires mut on "+loan["needs_mut"]+")"+
              (" until return." if ending else "."))
        if long not in retained:
            continue
        start=[x for x in records if x["node"]==r["node"] and x["fact"]["kind"]=="Reserve" and
               x["fact"]["loan"]==loan and x["body"]==r["body"]]
        if len(start)!=1 or start[0]["witness"]!="Point(At("+loan["issue"]+"))":
            continue
        why=[start[0],r]
        if ending:
            stop=[x for x in records if x["node"]==r["node"] and x["fact"]["kind"]=="End" and
                  x["fact"]["loan"]==loan and x["witness"]==r["witness"] and x["phrase"]=="Finish" and
                  x["body"]==r["body"]]
            if len(stop)!=1:
                continue
            why.append(stop[0])
        if " ".join(x["brief"]for x in why)!=long:
            continue
        yield [q["mark"],r["mark"],q["body"],loan["index"],loan["issue"],r["witness"],ending]

def check(job):
    tag,rel=job
    a,b=[get(B/path/rel)for path in ("hit-"+tag,"hit-"+tag+"-joined")]
    assert a["hash"]==b["hash"] and a["helperHash"]==before and b["helperHash"]==after
    data=None
    rows=[]
    for (i,x),(j,y)in zip(a["list"],b["list"],strict=True):
        assert i==j and {k:v for k,v in x.items() if k!="words"}=={k:v for k,v in y.items() if k!="words"},(rel,x,y)
        if x["words"]==y["words"]:continue
        assert x["words"][0]==y["words"][0]
        if data is None:
            data=get(B/tag/rel)
            assert a["hash"]==digest(data["timeline_panel"].encode())
        old,new=[split.split(q["words"][1])for q in (x,y)]
        assert old[:len(new)]==new and len(old)>len(new),(rel,old,new)
        for s in old[len(new):]:
            sites=[k for k in evidence(data,s,new) if x["id"] in k[:2]]
            assert sites,(rel,i,s)
            rows.append([tag,str(rel)[:-2],i,x["id"],x.get("hit"),s,y["words"][1],
                         json.dumps(sites,ensure_ascii=False,separators=(',',':'))])
    return tag,len(a["list"]),rows

if __name__=="__main__":
    _,out,helper,*tags=sys.argv
    before=digest(Path(helper).read_bytes())
    after=digest(Path(os.getenv("VIEWER","rustviz-lib/src/helpers.js")).read_bytes())
    queue=[(tag,f.relative_to(B/tag))for tag in tags for f in files(tag)]
    counts=Counter()
    with Path(out).open("w")as handle,ProcessPoolExecutor(int(os.getenv("JOBS",3)),
            mp_context=multiprocessing.get_context("fork"))as pool:
        tsv=csv.writer(handle,delimiter="\t",lineterminator="\n")
        tsv.writerow(["tag","file","node","id","hit","removed","kept","related proofs"])
        for tag,n,rows in pool.map(check,queue,chunksize=8):
            counts[tag,"files"]+=1
            counts[tag,"observations"]+=n
            counts[tag,"changed programs"]+=int(bool(rows))
            counts[tag,"changed hovers"]+=len({q[2]for q in rows})
            counts[tag,"omitted copies"]+=len(rows)
            tsv.writerows(rows)
    for k,n in sorted(counts.items()):
        print(*k,n)
