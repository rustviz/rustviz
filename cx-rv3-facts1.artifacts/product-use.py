"""Group open aggregate inputs by the actual consumers of the product."""
from collections import Counter,defaultdict
from pathlib import Path
import os,sys,zlib,json
sys.path.insert(0,'scripts')
from rv3_inventory import inventory
B=Path(os.environ["RUNDIR"])/"big"
tag,read=sys.argv[1:3]
prev=None
counts=Counter()
for line in open(B/(read+"-products.tsv")):
    g,slot,shape,mode,name,owner,row,writer,n,start,orig,*more=line.rstrip().split("\t")
    if slot!="temporary":continue
    if (name,owner)!=prev:
        prev=name,owner
        raw=next(b for b in map(json.loads,zlib.decompress((B/tag/(name+".rustc")).read_bytes()).splitlines()) if b["body"]==int(owner))
        events=[r["raw"] for r in inventory(raw)]
        by=defaultdict(list)
        targets=defaultdict(list)
        for i,e in enumerate(events):
            if not raw["blocks"][e["at"][0]]["real"] or raw["blocks"][e["at"][0]]["cleanup"]:continue
            if e["k"] in ("Move","Copy","Borrow","Reservation","Assignment","DropSite","GuardView"):
                by[e["place"]["local"]].append(i)
            if e["k"] in ("Assignment","CallResult"):
                targets[tuple(e["at"])].append(i)
    l=events[int(writer)]["place"]["local"]
    info=[]
    for i in by[l]:
        e=events[i]
        if i==int(writer) or e["k"] in ("Assignment","DropSite"):continue
        source=e["place"]["projection"]
        for dst in targets[tuple(e["at"])]:
            q=events[dst]
            d=q["place"]["local"]
            to="return" if not d else "name" if raw["vars"][d].get("names") else "temp"
            what=q.get("aggregate",{}).get("kind") if q.get("aggregate") else (q.get("callee") or q.get("op","")).split("::")[-1]
            info.append((i,dst,("part:" if source else "")+what+"-"+to))
    kind="|".join(sorted(set(i[2] for i in info)))
    key=g,shape,mode,kind or "no use"
    counts[key]+=1
    print(*key,name,owner,row,writer,n,start,orig,more[0],','.join(str(i[0])+'>'+str(i[1]) for i in info),sep="\t")
for k,v in counts.most_common():print(v,*k,file=sys.stderr)
