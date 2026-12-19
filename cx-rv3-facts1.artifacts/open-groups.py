"""Group open reader rows by rustc operation and by immediate writer/user.

This is for choosing the next work item. It assigns no credit.
"""
from collections import Counter,defaultdict
from pathlib import Path
import gzip,json,os,sys,zlib
sys.path.insert(0,"scripts")
from rv3_inventory import inventory,loc

root=Path(os.environ["RUNDIR"])/"big"
report,tag=sys.argv[1:3]
buckets=defaultdict(Counter)
witness={}
opened=defaultdict(lambda:defaultdict(dict))
with gzip.open(root/(report+".open.gz"),"rt") as src:
    for line in src:
        path,b,n,row,kind,_,family,local,_,ty=line.strip("\n").split("\t")
        opened[path][int(b)][int(n)]=(family,kind,row,int(local))
def where(e):
    s=sites[loc(e["at"])]
    k=e["k"]
    op=e.get("op") or ""
    group=e.get("aggregate")
    if group:
        op=group.get("name",group["kind"])
    if op=="Call":
        method=blocks[e["at"][0]].get("callee") or "indirect"
        op=method.split("::")[-1]+"()"
    if e.get("kind"):
        op=e["kind"].split(" ")[0]
    if s["macros"]:
        op="!"+s["macros"][0][1]+"/"+op
    return op or k
for path,d in opened.items():
    suite=path.split("/",1)[0] if path.startswith(("combos/","book/")) else "corpus"
    src=zlib.decompress((root/tag/(path+".rustc")).read_bytes())
    for body in map(json.loads,src.splitlines()):
        id=body["body"]
        if id not in d:
            continue
        sites,blocks=body["sites"],body["blocks"]
        items=[r["raw"]for r in inventory(body)]
        writers=defaultdict(list)
        reads=defaultdict(list)
        for n,e in enumerate(items):
            local=e["place"]["local"]
            if e["k"] in ("Assignment","CallResult","Parameter") and not e["place"]["projection"]:
                writers[local].append(e)
            if e["k"] in ("Move","Copy","Borrow","Reservation"):
                reads[local].append(e)
        for n,(family,k,row,l) in d[id].items():
            e=items[n]
            assert k==e["k"],(path,id,n,k)
            def one(z):
                return where(z[0]) if len(z)==1 else str(len(z))
            neighbor=""
            if k in ("Move","Copy","Borrow","Reservation"):
                neighbor="from "+one(writers[l])
            elif k in ("Assignment","CallResult"):
                neighbor="to "+one(reads[l])
            elif k in ("LoanEnd","Activation"):
                i=e.get("loan")
                if i is not None:
                    loan=body["loans"][i]
                    neighbor="via "+one(reads[loan["store"]["local"]])
            key=(k,where(e),neighbor)
            for cls in (family,"all"):
                buckets[suite,cls][key]+=1
                witness.setdefault((suite,cls,key),(path,id,n,row))
for group,count in sorted(buckets.items()):
    suite,cls=group
    print(suite,cls,sum(count.values()))
    for (k,shape,link),n in count.most_common(int(os.environ.get("TOP",50))):
        print(n,k,shape,link,*witness[suite,cls,(k,shape,link)],sep="\t")
