"""Triage a use of the contents of a reference before its receipt.
Verify any ordering claim with the separate rustc dump and browser.
"""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ["B"])


def read(proof):
    f=proof["fact"]
    if f["kind"] in ("Borrow","Reserve"):
        a=f["loan"]["source"]["id"]
        if a["projection"][:1]==["deref"]:return a["local"]
    if f["kind"]=="DirectLimit":
        return f["holder"]["id"]["local"]


def binding(proof):
    f=proof["fact"]
    if f["kind"]=="Store":dest=f['dest']
    elif f["kind"]=="Handoff":
        d=f["delivery"]
        if d["source_side"] or not isinstance(d["destination"],dict) or "Binding"not in d["destination"]:return
        dest=d["destination"]["Binding"]["dest"]
    else:return
    if dest["ty"]in ("Ref","MutRef","SharedRef","ImmRef") and not dest["id"]["projection"]:
        return dest["id"]["local"]


def examine(job):
    tag,path=job
    name=str(path.relative_to(B/tag))[:-2]
    d=get(path)
    groups=defaultdict(list)
    for p in d["audit"]["records"]:
        if p["panel"]=="timeline":groups[p['mark'],p['body']].append(p)
    counts=Counter(files=1)
    rows=[]
    for (mark,body),rr in groups.items():
        k=defaultdict(list)
        for j,r in enumerate(rr):
            n=binding(r)
            if n is not None:k[n].append(j)
        for i,r in enumerate(rr):
            n=read(r)
            if n not in k:continue
            ways=[j for j in k[n] if rr[j]["witness"]!=r["witness"]]
            if not ways:continue
            for j in ways:
                counts[r["fact"]["kind"],rr[j]["fact"]["kind"],j>i]+=1
            rows.append(dict(file=name,body=body,mark=mark,local=n,use=i,bindings=ways,
                records=[{q:p[q]for q in ("id","fact","witness","explain","brief","cue","arm")}for p in rr]))
    return counts,rows


if __name__=="__main__":
    totals=Counter()
    names=set()
    with ProcessPoolExecutor(int(os.getenv("JOBS",3)))as pool:
        for c,items in pool.map(examine,[(tag,p) for tag in sys.argv[1:]for p in files(tag)],chunksize=7):
            totals.update(c)
            for item in items:
                names.add(item["file"])
                print(json.dumps(item,ensure_ascii=False))
    print(totals,len(names),file=sys.stderr)
