"""Verify the visible statement at both times of a delayed transfer.

Read prior-values.json first. A transfer of a component into the new
tuple can end at a whole-value receipt. Keep these separate from receipts
for named fields. Use compiler-point order on each individual column.
"""
from collections import defaultdict,Counter
from pathlib import Path
from xml.etree.ElementTree import fromstring
from copy import deepcopy
import json, gzip,sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from prior_values import one_pass


def key(p):
    return json.dumps(p,sort_keys=True)


def reborrow_inputs(c):
    """Identify a reborrow only by following the actual compiler chain.

    The new reference has its own permission, its own place and,
    when rustc tracks it, a new loan number. In particular a move at
    the first point cannot certify a move at the other end.
    """
    raw={b["body"]:b for b in c["rustc"]}
    index=defaultdict(set)
    for w in c["witnesses"]:
        body=w["body"]
        loc={tuple(at):i for i,at in enumerate(w["locations"])}
        at=defaultdict(list)
        for e in raw[body]["events"]:
            if tuple(e["at"]) in loc:
                at[loc[tuple(e["at"])]].append(e)
        # Each suffix from an intermediate field is itself a route.
        # Require the origin to be a compiler-named reference.
        named={key(n["place"]) for v in raw[body]["vars"] for n in v.get("names",[])}
        for route in w["routes"]:
            last=route[-1]
            current=None
            reloan=None
            for n in route:
                dest=[x["place"] for x in at[n] if x["k"]=="Assignment"]
                if len(dest)!=1:
                    break
                ins=[x for x in at[n] if x["k"] in ("Borrow","Move","Copy")]
                if current is None:
                    if len(ins)!=1 or ins[0]["k"]=="Borrow":
                        break
                    original=ins[0]
                    if key(original["place"]) not in named:
                        break
                else:
                    use=[(j,x) for j,x in enumerate(ins) if x["place"]==current or
                         (x["place"]["local"]==current["local"] and not current["projection"]
                          and x["place"]["projection"]==["deref"] and x["k"]=="Borrow")]
                    if len(use)!=1:
                        break
                    j,via=use[0]
                    if via["k"]=="Borrow":
                        if via["place"]["projection"]!=["deref"]:
                            break
                        reloan=via
                    if len(ins)>1:
                        # Tuple aggregate. Keep the operand index when
                        # the following instruction selects one field.
                        fields=[x for x in at[n] if x["k"]=="Assignment" and
                                (x.get("aggregate") or {}).get("kind")=="tuple"]
                        if not fields:
                            break
                        dest=[{**dest[0],"projection":dest[0]["projection"]+[{"field":j}]}]
                current=dest[0]
            else:
                if reloan:
                    how="Shared" if reloan["kind"]=="Shared" else "Mutable"
                    index[(body,last,key(current),key(reloan["place"]),how,reloan.get("loan"))].add(
                        (key(original["place"]),original["k"]))
    return index


def records(page):
    c=page["checks"]
    ids=dict(c["marks"]["elements"])
    transfers=[]
    reborrows=reborrow_inputs(c)
    for node in fromstring(page["timeline_panel"]).iter():
        mid=node.get("data-rv-id")
        if mid not in ids or not node.get("data-rv-details"):
            continue
        i=ids[mid]
        m=c["marks"]["list"][i]
        if m["kind"] not in ["Arrow","Dot"]:
            continue
        steps=c["steps"][str(i)]
        detail=json.loads(node.get("data-rv-details"))
        for index,claims in enumerate(c["bullets"][str(i)]):
            item=detail["items"][index]
            for j in claims:
                for p,q in steps[j]:
                    body,part=m["reason"]["parts"][p]
                    cause=part["causes"][q]
                    what=cause["data"].get("Event",{}).get("what",{})
                    g=what.get("Transfer",{}).get("Give")
                    mode=None
                    if g is not None:
                        tip=g["to"]["at"]
                        if type(tip)!=dict or "Column" not in tip:
                            continue
                        x=g["from"]["value"]
                        y=g["to"]["value"].get("Place")
                        a=g["from"]["at"]["Column"][1]
                        endpoint=tip["Column"][1]
                        role="arrow" if m["kind"]=="Arrow" else "start"
                        method=g["method"]
                    else:
                        store=what.get("Store",{})
                        s=store.get("Moved",store.get("Copied"))
                        endpoint=cause["at"]
                        role="end"
                        a=None
                        if s is not None:
                            x=s["from"]
                            y=s["what"]
                            method="Move" if "Moved" in store else "Copy"
                        elif "Borrow" in store and store["Borrow"]["reborrow"]:
                            s=store["Borrow"]
                            loan=s["loan"]
                            y=s["by"].get("Holder") if type(s["by"])==dict else None
                            if not y:continue
                            args=(body,endpoint,key(y.get("place")),key(loan["what"].get("place")),
                                  loan["how"],loan.get("loan"))
                            match=reborrows[args]
                            if len(match)!=1:continue
                            px,method=next(iter(match))
                            label=loan["what"]["text"]
                            if not label.startswith("what the old value of ") or not label.endswith(" points to"):
                                continue
                            x=dict(text=label.removeprefix("what ").removesuffix(" points to"),place=json.loads(px))
                            mode="mutably" if loan["how"]=="Mutable" else "immutably"
                        else:
                            continue
                    pieces=[detail["pieces"][j-1] for j in item["pieces"]]
                    transfers.append(dict(mid=mid, index=index, role=role, text=item["text"],
                        pieces=pieces,body=body,method=method,a=a,z=endpoint,mode=mode,
                        x=x["text"],px=key(x.get("place")),
                        y=y["text"] if y else None,py=key(y.get("place") if y else None)))
    return transfers


def problems(group,source,expected):
    errors=[]
    for role in expected:
        if not any(t["role"]==role for t in group):
            errors.append("missing "+role)
    for t in group:
        if t["x"]!=source["x"] or t["method"]!=source["method"] or t["y"]!=source["y"]:
            errors.append("name")
        if not any(p in source["pieces"] for p in t["pieces"]):
            errors.append("piece")
        if not t["pieces"]:
            errors.append("empty")
        if source["x"].lower() not in t["text"].lower():
            errors.append("prior")
        if source["y"] and source["y"] not in t["text"]:
            errors.append("recipient")
        if t["mode"]:
            if "reborrow" not in t["text"] or (" "+t["mode"]) not in t["text"]:
                errors.append("reborrow")
        elif not ("copied" in t["text"] if t["method"]=="Copy" else "move" in t["text"]):
            errors.append("method")
    return errors


def pairs(steps,between):
    for a in steps:
        for b in steps:
            if a["role"]!="start" or b["role"]!="end" or a["px"]!=b["py"]:
                continue
            if a["mid"]!=b["mid"] or a["a"]==b["z"]:
                continue
            if between(a["a"],a["a"],b["z"]):
                yield a,b


def in_order(start, end):
    return start["index"] < end["index"]


def inspect(page,flags,stats):
    seen=records(page)
    disputed={item[0] for item in flags if item[7] or item[8]}
    evidence=[]
    for t in seen:
        if t["role"]!="arrow" or t["mid"] not in disputed:
            continue
        stats["arrow"]+=1
        named=t["y"] is not None
        roles=["arrow","start"]+(["end"] if named else [])
        group=[v for v in seen if v["body"]==t["body"] and v["z"]==t["z"] and
               v["px"]==t["px"] and v["py"]==t["py"] and (v["a"] is None or v["a"]==t["a"])]
        stats["named" if named else "component"]+=1
        errors=problems(group,t,roles)
        if not t["x"].startswith("the old value of "):
            errors.append("unmarked")
        if errors:
            evidence.append([t["mid"],errors,group])
            continue
        for role in roles:
            omitted=[v for v in group if v["role"]!=role]
            assert "missing "+role in problems(omitted,t,roles)
            stats["refused omission"]+=1
        for record in group:
            if record["mode"]:
                stats["reborrow"]+=1
                mutation=deepcopy(record)
                mutation["mode"]="immutably" if record["mode"]=="mutably" else "mutably"
                assert "reborrow" in problems([mutation],t,[record["role"]])
                stats["refused reborrow"]+=1
            for field,bad in [("pieces",[]),("text","other"),("x","other"),("method","wrong")]:
                mutation=deepcopy(record)
                mutation[field]=bad
                assert problems([mutation],t,[record["role"]])
                stats["refused "+field]+=1
    checked={t["mid"] for t in seen if t["role"]=="arrow"}
    if disputed-checked:
        evidence.append(["missing",sorted(disputed-checked)])
    for w in page["checks"]["witnesses"]:
        relevant=[v for v in seen if v["body"]==w["body"] and v["x"].startswith("the old value of ")]
        for start,end in pairs(relevant,one_pass(w)):
            stats["local order"]+=1
            if not in_order(start,end):
                evidence.append(["order",start,end])
            else:
                early,late=deepcopy(start),deepcopy(end)
                early["index"],late["index"]=late["index"],early["index"]
                assert not in_order(early,late)
                stats["refused opposite order"]+=1
    return evidence


def run(root):
    counts=Counter()
    errors={}
    for key,flags in json.load(open(root/"prior-values.json"))["cases"].items():
        page=json.load(gzip.open(root/"pages"/(key+".json.gz")))
        evidence=inspect(page,flags,counts)
        if evidence:
            errors[key]=evidence
    print(root.name,counts,len(errors),list(errors)[:5])
    (root/"prior-links.json").write_text(json.dumps(dict(stats=counts,errors=errors),ensure_ascii=False,indent=1)+"\n")
    return len(errors)


if __name__=="__main__":
    sys.exit(int(sum(run(Path(r)) for r in sys.argv[1:])>0))
