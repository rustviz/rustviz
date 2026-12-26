"""Check shared-reference examples by their declared types and MIR endpoints.

Read the 36 small functions in controls/levels.rs in generator order. An
unchanged reference variable can be reassigned exactly in the cases that
pass the inserted assignments in address_probes. Check both ends since an
arrow and its receipt can agree on the same wrong loan.
"""
from collections import Counter
from pathlib import Path
from xml.etree.ElementTree import fromstring
import gzip,json,sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from address_probes import levels


def faults(claim,expected):
    return [k for k,v in expected.items() if claim[k]!=v]


def run(p):
    page=json.load(gzip.open(p/"pages/levels.json.gz"))
    checks=page["checks"]
    counts=Counter()
    errors=[]
    ids=dict(checks["marks"]["elements"])
    tips={e.get("data-rv-id"):e.get("data-tooltip-text") for e in fromstring(page["timeline_panel"]).iter()}
    functions=(b for b in checks["rustc"] if b["kind"]=="Fn")
    for body,(layers,extra,out,kind) in zip(functions,levels(),strict=True):
        keep=kind=="keep"
        y="j" if keep else "h"
        x={"keep":"z","slot":"x","field":"x.0","element":"an element of x"}[kind]
        terminal=layers-out+1
        reborrow=terminal>0
        desc="transitively " if terminal>1 else ""
        name=f"what {x} {desc}points to" if reborrow else x
        verb="reborrows" if reborrow else "borrows"
        prediction=y+" "+verb+" "+name+" immutably."
        raw=[e for e in body["events"] if e["k"]=="Borrow"]
        assert len(raw)>=extra
        selected=raw[-1] if reborrow else raw[0]
        if reborrow:
            assert selected["place"]["projection"]==["deref"]*(extra+terminal)
        main={"what":name,"place":selected["place"],"how":"Shared","reborrow":reborrow,
              "holder":y,"loan":selected.get("loan"),"words":prediction}
        marks=Counter()
        for mid,i in ids.items():
            m=checks["marks"]["list"][i]
            if m["body"]!=body["body"] or m["kind"] not in ("Arrow","Dot"):continue
            for sentence in page["claims"].get(mid,[]):
                claim=sentence["claim"]
                v=claim.get("BorrowMade") if type(claim)==dict else None
                if not v:continue
                if m["kind"]=="Arrow":role="arrow"
                elif m["on"]["Column"]["label"]==y:role="receipt"
                else:role="source"
                marks[role]+=1
                actual={"what":v["what"]["text"],"place":v["what"].get("place"),"how":v["how"],
                        "reborrow":v.get("reborrow",False),"holder":v["by"]["Holder"]["text"],
                        "loan":v.get("loan"),"words":tips[mid]}
                counts[role]+=1
                problems=faults(actual,main)
                if problems:
                    errors.append([body["name"],mid,problems,main,actual])
                else:
                    for k in main:
                        assert faults({**actual,k:"other"},main)==[k]
                        counts["refused "+k]+=1
        assert marks==Counter(source=1,arrow=1,receipt=1),(body["name"],marks)
        counts["through" if reborrow else "retained"]+=1
    print(p.parent.name,counts,len(errors),Counter(x for e in errors for x in e[2]))
    (p/"address-levels.json").write_text(json.dumps(dict(stats=counts,errors=errors),ensure_ascii=False,indent=1)+"\n")
    return len(errors)


if __name__=="__main__":sys.exit(int(sum(run(Path(a)) for a in sys.argv[1:])>0))
