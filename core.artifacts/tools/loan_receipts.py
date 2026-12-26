"""Link the loan on each incoming arrow to the receiving variable's dot.

Use a place, MIR point, loan and delivered mode, not matching row labels.
A non-reference such as a struct can receive a component by reference
without becoming a reference itself. Count these cases separately.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from copy import deepcopy
import json,gzip,sys,os


def subjects(c,k):
    for mid,i in c["marks"]["elements"]:
        m=c["marks"]["list"][i]
        if m["kind"]!=k:continue
        for body,part in m["reason"]["parts"]:
            for z in part["causes"]:
                e=z["data"].get("Event",{}).get("what",{})
                if e:yield mid,m,body,z,e


def check(terms,expected):
    if any(a==expected for _,a in terms):return None
    if not terms:return "no receipt"
    k=next((k for k in expected if not any(a[k]==expected[k] for _,a in terms)),None)
    return k or "no joint match"


def signature(h,issuer,reborrow):
    return dict(holder=h,loan=issuer.get("loan"),place=issuer["what"].get("place"),
                label=issuer["what"]["text"],how=issuer["how"],reborrow=bool(reborrow))


def audit(path):
    data=json.load(gzip.open(path))
    c=data["checks"]
    stats=Counter()
    bad=[]
    places={r["body"]:r["vars"] for r in c["rustc"]}
    w={r["body"]:r for r in c["witnesses"]}
    issues={}
    for b in c["rustc"]:
        body=b["body"]
        if body not in w:continue
        at={tuple(p):i for i,p in enumerate(w[body]["locations"])}
        for e in b["events"]:
            if e["k"]=="Borrow" and tuple(e["at"]) in at:
                issues[body,at[tuple(e["at"])]]=e
    incoming=defaultdict(list)
    for mid,m,b,z,event in subjects(c,"Dot"):
        store=event.get("Store",{})
        if not store:continue
        s=store.get("Borrow")
        for p in m["on"]["Column"]["places"]:
            key=b,z["at"],json.dumps(p,sort_keys=True)
            if s:incoming[key].append((mid,signature(s["by"],s["loan"],s["reborrow"])))
    routes=defaultdict(list)
    for b,r in w.items():
        for route in r["routes"]:
            routes[b,route[0],route[-1]].append(route)
    for mid,m,b,z,event in subjects(c,"Arrow"):
        a=event.get("Transfer",{}).get("Lend")
        if not a:continue
        stats["lend arrows"]+=1
        to=a["to"]
        at=to["at"]
        if type(at)!=dict or "Column" not in at:continue
        stats["column"]+=1
        holder=to["value"]
        h=holder.get("Holder") if type(holder)==dict else None
        if not h or not h.get("place"):
            stats["other destination"]+=1
            continue
        p=h["place"]
        n=at["Column"][1]
        src=a["from"]["value"]
        key=b,n,json.dumps(p,sort_keys=True)
        receipts=incoming[key]
        if p["projection"]:stats["projected"]+=1
        if not receipts and (p["projection"] or not places[b][p["local"]]["ref"]):
            stats["components or projections without direct receipt"]+=1
            continue
        dur=a["duration"]
        if type(dur)!=dict or "Borrow" not in dur:continue
        d=dur["Borrow"]
        expected=signature(holder,d.get("shared") or src,d.get("shared") or d["reborrow"])
        chain=routes[b,z["at"],n]
        scope="normal"
        for route in chain:
            for q in route[1:]:
                r=issues.get((b,q))
                if not r:continue
                proj=r["place"]["projection"]
                if proj[:2]!=["deref","deref"]:continue
                scope="through "+str(len(proj))
                if expected["place"]==r["place"] and expected["loan"]==r.get("loan"):
                    stats["arrow names through loan"]+=1
                else:
                    stats["other intermediate borrow"]+=1
        stats[scope]+=1
        stats["checked"]+=1
        problem=check(receipts,expected)
        if problem:
            stats["failed "+scope]+=1
            bad.append([mid,problem,scope,chain,expected,receipts])
            continue
        for label in expected:
            other=deepcopy(expected)
            other[label]="incorrect"
            assert check(receipts,other)
            stats["refused "+label]+=1
        assert check([],expected)=="no receipt"
        stats["refused omission"]+=1
    return stats,bad


def run(root):
    stats=Counter()
    errors={}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        names=json.load(open(root/"sources.json"))
        paths=(root/"pages"/(k+".json.gz") for k in names)
        for k,(counts,bad) in zip(names,pool.map(audit,paths,chunksize=8)):
            stats.update(counts)
            if bad:errors[k]=bad
    sizes=Counter(x[1] for v in errors.values() for x in v)
    print(root.name,len(errors),sizes,stats,flush=True)
    (root/"loan-receipts.json").write_text(json.dumps(dict(stats=stats,mistakes=sizes,errors=errors),ensure_ascii=False,indent=1)+"\n")
    return len(errors)


if __name__=="__main__":sys.exit(int(sum(run(Path(x)) for x in sys.argv[1:])>0))
