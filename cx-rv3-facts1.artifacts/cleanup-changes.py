"""Check every reclassification at a fixed product. No access to the audit or to SVG grant IDs."""
import csv, hashlib, os, sys, json, zlib
from collections import Counter,deque
from pathlib import Path
from links.evidence import records
base=Path(os.environ["RUNDIR"])/"big"
old,new,version=sys.argv[1:4]
log=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
log.writerow("suite program body index line event field before after at to entry unwind_path lowered source".split())
counts=Counter()
def site(p):return "bb%d[%d]" % tuple(p)
def verify(n,q,b):
    # Walk from every explicitly panicking normal terminator. Only
    # accept the exact outbound cleanup edge or a point reached through
    # blocks that are all in rustc's cleanup partition.
    blocks=b['blocks']
    at=q["at"]; k=at[0]; to=q["to"]
    assert q["lane"]=="cleanup" and at[1]<=blocks[k]["end"][1]
    assert not any(live_at==at for loan,live_at in b["cleanup_keeps"])
    if to:
        assert to in (blocks[k]["targets"] if blocks[k]["end"]==at else [[k,at[1]+1]])
    queue=deque()
    for j,x in enumerate(blocks):
        if x.get('panic') and not x["cleanup"] and x['real']:
            assert all(blocks[y[0]]["cleanup"] for y in x["targets"])
            for y in x["targets"]:queue.append((j,[y[0]]))
    routes=[]
    seen=set()
    while queue:
        start,p=queue.popleft()
        step=p[-1]
        if (start,step) in seen:continue
        seen.add((start,step))
        assert blocks[step]["cleanup"]
        if step==k or (k==start and at==blocks[k]["end"] and to==[step,0] and len(p)==1):
            routes.append((start,p))
        for nxt,_ in blocks[step]["targets"]:queue.append((start,p+[nxt]))
    assert routes,(n,q)
    if q["k"]=="RuntimeDrop":
        lower=[d for d in b["runtime"] if d["at"]==at and d["place"]==q["place"]]
        graph={d["bb"]:d for d in b["runtime_graph"]}
        assert lower and all(d["cleanup"] and graph[d["runtime"][0]]["cleanup"] and
                             graph[d["runtime"][0]]["at"]==at for d in lower)
        runtime=[site(d["runtime"])for d in lower]
    else:
        runtime=[]
    first=sorted({site(blocks[start]["end"])+" "+blocks[start]["callee"]for start,p in routes})
    return "; ".join(first),"; ".join("→".join(map(str,[start,*p])) for start,p in routes),",".join(runtime)
for a,b in zip(records(old),records(new),strict=True):
    n=a["program"]
    assert b["program"]==n and a["compiler"]==b["compiler"]
    s=n.split("/")[0] if n.startswith(("book/","combos/")) else "corpus"
    counts["programs",s]+=1
    raw=None
    for l,r in zip(a["events"],b["events"],strict=True):
        counts["events",s]+=1
        if l==r:continue
        assert {k:v for k,v in l.items() if k not in ("links","result")}=={
                k:v for k,v in r.items() if k not in ("links","result")}
        if l["result"]==r["result"]:
            assert [a["claims"][key]for key in l["links"]]==[b["claims"][key]for key in r["links"]],n
            counts["renumbered links",s]+=1
            continue
        assert l["result"] in ("stated","missing") and r["result"]=="C6" and not r["links"]
        if raw is None:
            data=zlib.decompress((base/version/(n+".rustc")).read_bytes())
            assert hashlib.sha256(data).hexdigest()==a["compiler"]
            raw={d["body"]:d for d in map(json.loads,data.splitlines())}
            src=(base.parent/"dirs/task/ref/combos/programs"/n[7:] if s=="combos"
                else Path("rustviz-plugin/tests")/n).read_text().splitlines()
            counts["affected",s]+=1
        label,route,lower=verify(n,r,raw[r["body"]])
        counts["changed",s,l["result"]]+=1
        log.writerow([s,n,r["body"],r["index"],r["line"],r["k"],json.dumps(r["place"],separators=(',',':')),
            l["result"],r["result"],site(r["at"]),site(r["to"])if r["to"] else "",label,route,lower,
            src[r["line"]-1].strip().replace("\t"," ")])
print(counts,file=sys.stderr)
