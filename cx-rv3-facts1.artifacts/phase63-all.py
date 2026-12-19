"""Re-find the changed proof families in standalone --emit=mir NLL dumps.

Take the operation tuple, not a producer fact ID. Check the initialized
borrow slot, the real first call input and activation, and any natural
return edge. Save the exact path operands and reader quotes as evidence.
"""
from collections import Counter
import sys
from pathlib import Path
import os,json,zlib,gzip,re

b=Path(os.environ['B'])
def points(file):
 bb=None;result={}
 for text in file.read_text().splitlines():
    m=re.fullmatch(r"    bb(\d+)(?: \(cleanup\))?: \{",text)
    if m:bb,idx=int(m[1]),0
    elif text=="    }":bb=None
    elif bb is not None and re.match(r"^        \S",text):
        op=text.split("//",1)[0].strip()
        if op: result[bb,idx]=op;idx+=1
 return result

tag,version,folder=sys.argv[1:]
focus={}
for line in (b/(tag+'-transition.tsv')).read_text().splitlines():
    q=line.split("\t")
    if q[8] in ("different premise","additional"):
        focus[q[3],int(q[4]),int(q[5])]=q[8]
seen=set()
totals=Counter()

def one(rows):
    row,=rows
    return row

for rec in map(json.loads,gzip.open(b/(tag+'-transition.jsonl.gz'))):
    name=rec["program"]
    v=rec["event"]
    owner=v["body"]
    key=name,owner,v["index"]
    if key not in focus:
        continue
    assert key not in seen
    seen.add(key)
    raw=one(r for r in map(json.loads,zlib.decompress((b/version/(name+'.rustc')).read_bytes()).splitlines())
            if r["body"]==owner)
    f=b/folder/(Path(name).stem+"."+raw["name"].replace("::","-")+".nll.0.mir")
    pts=points(f)
    at=tuple(v["at"])
    op=pts[at]
    kind=v["k"]
    e=one(ev for ev in raw["events"] if (ev["k"],ev["at"],ev["place"],ev.get("successor"))==
          (kind,v["at"],v["place"],v["to"]))
    if kind=="ReferenceLastUse":
        assert not e["also_defines"] and not e["place"]["projection"]
        q=one(ev for ev in raw["events"] if ev["k"]=="Reservation" and ev["at"]==v["at"]
              and ev["place"]==dict(local=e["place"]["local"],projection=["deref"]))
        loan=raw["loans"][q["loan"]]
    elif kind in ("Assignment","Move"):
        assert not e["place"]["projection"]
        if kind=="Assignment":
            assert e["op"]=="Ref"
        else:
            assert e["op"]=="Call" and e["ordinal"]==1
        loan=one(x for x in raw["loans"] if x["store"]==e["place"] and
                 x["activate" if kind=="Move" else "at"]==e["at"])
    else:
        assert kind in ("Activation","Reservation","LoanEnd")
        loan=raw["loans"][e["loan"]]
        assert e["place"]==loan["place"]
        if kind=="LoanEnd":
            assert not e["imaginary"] and e["successor"][1]==0
            assert re.search(r"(?:return: | -> )bb"+str(e["successor"][0])+r"\b",op)
        else:
            assert loan["activate" if kind=="Activation" else "at"]==e["at"]
    assert loan["kind"]=="Mut { kind: TwoPhaseBorrow }"
    reserve=pts[tuple(loan["at"])]
    activation=pts[tuple(loan["activate"])]
    store="_"+str(loan["store"]["local"])
    root="_"+str(loan["place"]["local"])
    assert loan["place"]["projection"] in ([],["deref"])
    source="(*"+root+")" if loan["place"]["projection"] else root
    assert reserve==store+" = &mut "+source+";",(key,reserve)
    assert re.search(r"\(move "+store+r"[,)]",activation),(key,activation)
    assert op in (reserve,activation)
    if focus[key]=="different premise":
        # The saved result flows through its normal successor. The release
        # is within that successor, not on the method's return edge.
        end=one(x for x in raw["events"] if x["k"]=="LoanEnd" and not x["imaginary"] and
                x["loan"]==loan["loan"] and x["at"]==[13,1] and x["successor"]==[13,2])
        assert loan["activate"]==[8,3] and "as_mut(move _25) -> [return: bb13," in activation
        saved=[pts[13,0],pts[13,1],pts[13,2]]
    else:
        saved=[]
    totals[focus[key],kind]+=1
    cite=one(rec["after"])["cites"]
    assert cite and all(t["hit"] and all(t["quotes"]) for t in cite)
    print(json.dumps(dict(key=key,kind=kind,event=e,line=v["line"],file=f.name,reserve=[loan["at"],reserve],
                          active=[loan["activate"],activation],successor=saved,op=op,claims=cite),ensure_ascii=False))
assert set(focus)==seen
print("matched",len(seen),"in",len({k[0] for k in seen}),dict(totals),file=sys.stderr)
