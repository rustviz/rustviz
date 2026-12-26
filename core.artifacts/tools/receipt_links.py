"""Follow disjoint writes from receipt_paths through the visible captions.

Check the certificate against the source map and both successor blocks,
then every receipt against the claim, bullet and final printed qualifier.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from copy import deepcopy
from pathlib import Path
from xml.etree.ElementTree import fromstring
import gzip,json,sys,os,re


def effect(value):
    v=deepcopy(value)
    if "Borrow" in v:
        # Borrowing the very same place with the same permission on
        # both paths is a definite receipt. Loan numbers still differ.
        v["Borrow"]["loan"].pop("loan",None)
    return v


def proof(w,fork):
    if not fork or fork["entering"] or fork["failure_only"]:return False
    n=fork["at"]
    m=w["forks"]["choices"].get(str(n),{})
    a,b=fork["along"]
    incoming=w["forks"]["incoming"]
    return (a!=b and n in incoming[a] and n in incoming[b] and
            m.get("kind")==fork["kind"] and m.get("source")==fork["source"])


def check(w,possible,certificate,typed,claims,items):
    if typed!=possible:return "reason"
    if possible and not any(proof(w,x) for x in certificate):return "proof"
    if not claims or any(may!=possible for may in claims):return "claim"
    if not items or any(bool(re.search(r"\bmay\b",x,re.I))!=possible for x in items):return "bullet"


def forwards(c,w,producer,borrow,piece):
    """A call or literal, then a reborrow of its result at the same span.

    The operand route only starts at the borrow. Verify both producers
    against rustc, including the exact scratch place, before extending it.
    """
    b=next(b for b in c["rustc"] if b["body"]==w["body"])
    loc=w["locations"][producer]
    if b["sites"]["bb{}[{}]".format(*loc)]["span"]!=piece:return False
    for e in b["events"]:
        if e["at"]!=loc or e["k"] not in ("Assignment","CallResult"):continue
        p=e.get("place")
        if not p or p["projection"]:continue
        for x in b["events"]:
            if x["at"]!=w["locations"][borrow] or x["k"]!="Borrow":continue
            if x["place"]==dict(local=p["local"],projection=["deref"]):return True
    return False


def inspect(job):
    key,path,groups=job
    pg=json.load(gzip.open(path))
    c=pg["checks"]
    stats=Counter()
    bad=[]
    tips={e.get("data-rv-id"):e.get("data-rv-details") for e in fromstring(pg["timeline_panel"]).iter()}
    ids=dict(c["marks"]["elements"])
    ws={w["body"]:w for w in c["witnesses"]}
    for mid,body,which,others,kind,recs in groups:
        i=ids[mid]
        w=ws[body]
        mark=c["marks"]["list"][i]
        steps=c["steps"][str(i)]
        links=c["bullets"][str(i)]
        stores=[]
        for n,(b,part) in enumerate(mark["reason"]["parts"]):
            if b!=body:continue
            for j,z in enumerate(part["causes"]):
                what=z["data"].get("Event",{}).get("what",{})
                if "Store" in what or "Result" in what.get("Transfer",{}):stores.append((n,j,z))
        n,j,z=stores[which]
        origin,at,typed,_,supply=recs[which]
        if at!=z["at"]:raise ValueError("wrong store")
        possible=any(effect(supply)!=effect(recs[k][4]) for k in others)
        stats["different" if possible else "same source"]+=1
        if z.get("supplier") is not None:
            if origin!=at and origin!=z["supplier"]:
                if forwards(c,w,z["supplier"],origin,z["piece"]):
                    stats["reborrow of a scratch result"]+=1
                    assert not forwards(c,w,z["supplier"],origin,[-1,-1])
                    stats["refused unrelated span"]+=1
                else:
                    bad.append([mid,"origin",origin,z["supplier"]])
            stats["earlier input"]+=1
        bids=[k for k,refs in enumerate(steps) if [n,j] in refs]
        claims=[pg["claims"][mid][k].get("may",False) for k in bids]
        detail=json.loads(tips[mid]) if tips.get(mid) else {"items":[]}
        items=[detail["items"][k]["text"] for k,lst in enumerate(links) if set(lst).intersection(bids)]
        cert=z.get("forks",[])
        error=check(w,possible,cert,typed,claims,items)
        if error:
            bad.append([mid,error,possible,which,items,cert])
            continue
        for field,fault in [("reason",lambda a:a.__setitem__(1,not typed)),
                            ("claim",lambda a:a.__setitem__(2,[not possible])),
                            ("missing",lambda a:a.__setitem__(2,[])),
                            ("text",lambda a:a.__setitem__(3,["never"] if possible else ["may"]))]:
            sample=[cert,typed,claims,items]
            fault(sample)
            assert check(w,possible,*sample)
            stats["refused "+field]+=1
        if possible:
            for field in ("along","source","kind"):
                wrong=deepcopy(cert)
                for f in wrong:
                    if field=="along":f["along"][1]=f["along"][0]
                    if field=="source":f["source"]=[0,0]
                    if field=="kind":f["kind"]="other"
                assert check(w,possible,wrong,typed,claims,items)=="proof"
                stats["refused "+field]+=1
    return key,stats,bad


def run(root):
    sources=json.load(open(root/"receipt-paths.json"))["cases"]
    stats=Counter()
    errors={}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        jobs=((k,root/"pages"/(k+".json.gz"),v) for k,v in sources.items())
        for k,ct,bad in pool.map(inspect,jobs,chunksize=2):
            stats.update(ct)
            if bad:errors[k]=bad
    counts=Counter(x[1] for v in errors.values() for x in v)
    print(root.name,len(sources),len(errors),counts,stats,flush=True)
    (root/"receipt-links.json").write_text(json.dumps(dict(stats=stats,mistakes=counts,errors=errors),ensure_ascii=False,indent=1)+"\n")
    return len(errors)


if __name__=="__main__":sys.exit(int(sum(run(Path(a)) for a in sys.argv[1:])>0))
