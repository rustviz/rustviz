"""Prove or refuse each reported end-before-delivery anomaly.

Retain the old screen intact. Insist on the direct temporary written
by the call, the drop of the destination, the original LoanEnd and
the assignment from that temporary to that destination, in rustc's
record. Then require the exact store and result as joint evidence in
the finished hover, with the release before delivery.
"""
from pathlib import Path
import gzip,json,sys


def one(root,row):
    key,(mid,(end,producer,x,y),text)=row
    doc=json.load(gzip.open(root/"pages"/(key+".json.gz")))
    c=doc["checks"]
    marks=c["marks"]
    i=dict(marks["elements"])[mid]
    steps=c["steps"][str(i)]
    def fact(p):
        part,j=p
        b,info=marks["list"][i]["reason"]["parts"][part]
        return b,info["causes"][j]
    assert x<y
    (body,r),=[fact(p) for p in steps[x] if fact(p)[1]["fact"]==end]
    (b,q),=[fact(p) for p in steps[y] if fact(p)[1]["fact"]==producer]
    tip=q["data"]["Event"]["what"]["Transfer"]["Result"]
    _,delivery=tip["to"]["at"]["Column"]
    assert tip["from"]["Call"]==q["at"]
    (a,z),=[fact(p) for p in steps[y]
        if fact(p)[1]["data"]["Event"]["what"].get("Store")==tip["to"]["value"]]
    assert a==b==body and z["at"]==delivery
    raw=next(t for t in c["rustc"] if t["body"]==body)
    w=next(t for t in c["witnesses"] if t["body"]==body)
    loan=w["releases"][r["fact"]["End"]]["loan"]
    call,release,store=[w["locations"][u] for u in (q["at"],r["at"],delivery)]
    who=tip["to"]["value"]["Into"]["what"]["place"]
    def find(k,at,**attrs):
        item,=[e for e in raw["events"] if e["k"]==k and e["at"]==at and
               all(e[a]==b for a,b in attrs.items())]
        return {a:item[a] for a in ('at','k','place','loan','successor','callee') if a in item}
    result=find("CallResult",call)
    events=[result,find("DropSite",release,place=who),
            find("LoanEnd",release,loan=loan,successor=store,imaginary=False),
            find("Move",store,place=result["place"]),find("Assignment",store,place=who)]
    assert result["place"]!=who and result["successor"]==[release[0],0]
    assert [store[0],0] in raw["blocks"][release[0]]["targets"]
    return dict(key=key,mid=mid,body=body,fn=raw["name"],hover=text,events=events,
                steps=steps,sentences=[next(iter(s["claim"])) for s in doc["claims"][mid]])


def run(root):
    previous=json.loads((root/"event-coverage.json").read_text())
    kind="error end before a step with its loan"
    total=previous["counts"].get(kind,[0])[0]
    proofs=[one(root,r) for r in previous["examples"].get(kind,[])]
    assert len(proofs)==total
    print(root.name,len(proofs),"receipts with complete delivery proof")
    (root/"delivery.json").write_text(json.dumps(proofs,indent=1,sort_keys=True)+"\n")


if __name__=="__main__":
    for d in sys.argv[1:]:
        run(Path(d))
