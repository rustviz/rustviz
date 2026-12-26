"""Match a mutable origin and the shared loan it supplies independently."""
from pathlib import Path
from copy import deepcopy
from collections import defaultdict,Counter
import json,sys,gzip,re
from xml.etree.ElementTree import fromstring


def claims(page,c,mid,b,predicate):
    i=dict(c["marks"]["elements"])[mid]
    mark=c["marks"]["list"][i]
    out=[]
    for j,refs in enumerate(c["steps"][str(i)]):
        for p,q in refs:
            body,part=mark["reason"]["parts"][p]
            if b==body and predicate(part["causes"][q]):
                obj=page["claims"][mid][j]
                for k in [obj["claim"]]+obj.get("also",[]):
                    if "BorrowMade" in k:
                        out.append(k["BorrowMade"])
                break
    return out


def pair(printed,first,last,target):
    if len(printed)!=2:
        return "number"
    a,b=printed
    if a.get("by")!="ThisLine":
        return "named first"
    if a.get("loan")!=first.get("loan") or a.get("how")!="Mutable":
        return "initial"
    if b.get("by")!=target or not b.get("reborrow") or b["how"]!="Shared":
        return "received"
    if b.get("loan")!=last.get("loan") or b["what"].get("place")!=last["place"]:
        return "identity"
    if a["what"]["text"]!=b["what"]["text"] or a["what"].get("place")!=first["place"]:
        return "origin"
    return None


def audit(path,records,counts,errors):
    page=json.load(gzip.open(path))
    c=page["checks"]
    idx=dict(c["marks"]["elements"])
    w={b["body"]:b for b in c["witnesses"]}
    raw={b["body"]:b for b in c["rustc"]}
    text={e.get("data-rv-id"):e.get("data-tooltip-text","") for e in fromstring(page["timeline_panel"]).iter()}
    events={}
    arrows=defaultdict(list)
    ends=defaultdict(list)
    for mid,i in idx.items():
        m=c["marks"]["list"][i]
        if m["kind"] not in ["Dot","Arrow"]:
            continue
        for body,part in m["reason"]["parts"]:
            for z in part["causes"]:
                event=z["data"].get("Event",{}).get("what",{})
                if "Store" in event:
                    ends[body,z["at"]].append(mid)
                if m["kind"]=="Arrow" and "Lend" in event.get("Transfer",{}):
                    arrows[body,z["at"]].append(mid)
    for body,rs in raw.items():
        if body not in w:
            counts["raw bodies without marks"]+=1
            continue
        positions={tuple(loc):i for i,loc in enumerate(w[body]["locations"])}
        for e in rs["events"]:
            if e["k"]=="Borrow" and tuple(e["at"]) in positions:
                events[body,positions[tuple(e["at"])]]=e
    held=set()
    for r in records:
        if not r["how"].startswith("mut ->") or not r["how"].endswith("shared"):
            continue
        body,route,mid=r["body"],r["route"],r["mid"]
        seq=[events[body,n] for n in route if (body,n) in events]
        first,last=seq[0],seq[-1]
        assert first["kind"].startswith("Mut") and last["kind"]=="Shared"
        if not all(s["place"]["projection"]==["deref"] for s in seq[1:]):
            counts["different projection"]+=1
            continue
        counts["candidates"]+=1
        held.add((body,first["loan"]))
        start,stop=route[0],route[-1]
        target=r["target"]
        for current in [mid]+arrows[body,start]:
            counts["source" if current==mid else "arrow"]+=1
            def lent(z):
                return z["at"]==start and "Lend" in z["data"].get("Event",{}).get("what",{}).get("Transfer",{})
            words=claims(page,c,current,body,lent)
            bad=pair(words,first,last,target)
            if bad:
                errors.append([path.name,current,bad,words,r])
                continue
            for label,change in [
                ("no receipt",lambda t:t.pop()),
                ("reversed",lambda t:t.reverse()),
                ("loan",lambda t:t[1].update(loan=first["loan"])),
                ("permission",lambda t:t[1].update(how="Mutable")),
                ("place",lambda t:t[1]["what"].update(place=first["place"])),
                ("holder",lambda t:t[0].update(by=target)),
            ]:
                probe=deepcopy(words)
                change(probe)
                assert pair(probe,first,last,target),(label,r)
                counts["refused "+label]+=1
            if not re.search(r"\bmutably\b.*\bimmutably\b",text[current]):
                errors.append([path.name,current,"visible modes",text[current]])
        if r["receiver"]=="Column":
            receiver=target.get("Holder",{}).get("place")
            records_here=set(ends[body,stop])
            actual=[n for n in records_here if receiver in c["marks"]["list"][idx[n]]["on"]["Column"]["places"]]
            if not actual:
                errors.append([path.name,mid,"no receipt",list(records_here),r])
            for n in actual:
                def store(z):
                    return z["at"]==stop and "Store" in z["data"].get("Event",{}).get("what",{})
                xs=claims(page,c,n,body,store)
                if any(v["how"]=="Shared" and v.get("loan")==last.get("loan") and v.get("by")==target and
                       v.get("reborrow") and v["what"].get("place")==last["place"] for v in xs):
                    counts["received"]+=1
                else:
                    errors.append([path.name,n,"receipt",xs,r])
    for mid,i in idx.items():
        m=c["marks"]["list"][i]
        for s in page["claims"].get(mid,[]):
            if type(s["claim"])!=dict:continue
            a=s["claim"].get("Borrowed")
            if not a or (m["body"],a.get("loan")) not in held:
                continue
            counts["later restriction"]+=1
            if a["how"]!="Mutable" or not a.get("indirect") or "kept alive" not in text[mid]:
                errors.append([path.name,mid,"restriction",a])


def run(root):
    cases=json.load(open(root/"handoffs-dots.json"))["cases"]
    counts=Counter()
    errors=[]
    for k,records in cases.items():
        if any(r["how"].startswith("mut ->") and r["how"].endswith("shared") for r in records):
            audit(root/"pages"/(k+".json.gz"),records,counts,errors)
    print(root.name,counts,len(errors),Counter(e[2] for e in errors))
    (root/"handoff-links.json").write_text(json.dumps(dict(stats=counts,errors=errors),ensure_ascii=False,indent=1)+"\n")
    return len(errors)


if __name__=="__main__":sys.exit(int(sum(run(Path(p)) for p in sys.argv[1:])>0))
