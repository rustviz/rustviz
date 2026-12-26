"""A routed reference can be created again before the final assignment.

Find them independently, using MIR Borrow and storage events at the
intermediate locations exported to the checks. Keep each distinct input
and path. Both single loans and endpoint kinds matter.
"""
from collections import defaultdict,Counter
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
import json,sys,os,gzip


def kind(how):
    return "mut" if how.startswith("Mut") else "shared" if how=="Shared" else "other"


def receiver(tip):
    return next(iter(tip)) if type(tip)==dict else tip


def analyze(args):
    path,role=args
    data=json.load(gzip.open(path))
    c=data["checks"]
    rustc={b["body"]:b for b in c["rustc"]}
    steps={}
    routes=defaultdict(list)
    for w in c["witnesses"]:
        body=w["body"]
        by_location={tuple(x):i for i,x in enumerate(w["locations"])}
        for loan in rustc[body]["events"]:
            if loan["k"]!="Borrow":
                continue
            where=by_location.get(tuple(loan["at"]))
            if where is not None:
                steps[body,where]=loan
        for route in w["routes"]:
            routes[body,route[0]].append(route)
    counts=Counter()
    result=[]
    for mid,idx in c["marks"]["elements"]:
        mark=c["marks"]["list"][idx]
        if mark["kind"]!=role:
            continue
        for body,part in mark["reason"]["parts"]:
            for cause in part["causes"]:
                tx=cause["data"].get("Event",{}).get("what",{}).get("Transfer",{})
                for event in ("Lend","Give"):
                    q=tx.get(event)
                    if not q:
                        continue
                    source=q["from"]["at"]
                    target=q["to"]["at"]
                    if receiver(source)!="Column":
                        continue
                    s,a=source["Column"]
                    dest=receiver(target)
                    z=target["Column"][1] if dest=="Column" else target.get("Call") if dest=="Call" else None
                    label=q["method"] if event=="Give" else kind(steps[body,a]["kind"]) if (body,a) in steps else "other"
                    counts["all "+label]+=1
                    for route in routes[body,a]:
                        if z is not None and z!=route[-1]:
                            continue
                        chain=[(n,steps[body,n]) for n in route[1:] if (body,n) in steps]
                        if not chain:
                            continue
                        n,last=chain[-1]
                        kinds=[kind(l["kind"]) for n,l in chain]
                        stars=last["place"]["projection"].count("deref")
                        p=label+" -> "+" -> ".join(kinds)
                        counts[p]+=1
                        counts[p+" "+dest+" "+str(stars)]+=1
                        before=q["from"]["value"]
                        what=before if event=="Give" else before["what"]
                        seen=kind(before["how"].replace("Mutable","Mut")) if event=="Lend" else None
                        entry=dict(mid=mid,body=body,route=route,how=p,receiver=dest,stars=stars,
                                   name=what["text"],observed=seen,target=q["to"]["value"],
                                   new=[l["loan"] for n,l in chain])
                        if event=="Lend" and seen!=kinds[-1]:
                            counts["label differs"]+=1
                        result.append(entry)
    return counts,result


def run(root,role):
    names=json.load(open(root/"sources.json"))
    stats=Counter()
    cases={}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        paths=((root/"pages"/(k+".json.gz"),role) for k in names)
        for k,(counts,records) in zip(names, pool.map(analyze,paths,chunksize=8)):
            stats.update(counts)
            if records:cases[k]=records
    print(root.name,len(cases),stats,flush=True)
    (root/("handoffs"+("-dots" if role=="Dot" else "")+".json")).write_text(json.dumps(dict(stats=stats,cases=cases),ensure_ascii=False,indent=1)+"\n")


if __name__=="__main__":
    for r in sys.argv[1:]:
        run(Path(r),os.environ.get("HANDOFF_KIND","Arrow"))
