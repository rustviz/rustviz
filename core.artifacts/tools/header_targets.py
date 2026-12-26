"""Compare a header's rules with rustc's Copy answer at each level.

The Copy answer for the reference, its target and its element can all
differ. Join by the compiler place of the column, including projections.
Read both the printed header and the data backing its individual items.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys,re
from xml.etree.ElementTree import fromstring
sys.path.insert(0,str(Path(__file__).parent))
from overload_headers import inputs,origin,key as address


def key(p):
    return p["local"],json.dumps(p["projection"],sort_keys=True)


def valid(rule,needed,found):
    return len(found[rule])==int(needed)


def inspect(file):
    return examine(json.load(gzip.open(file)))


def examine(page):
    c=page["checks"]
    inventory={}
    for b in c["rustc"]:
        for p,ref,idx in b["copy_targets"]:
            name=b["body"],key(p)
            assert inventory.setdefault(name,(ref,idx))==(ref,idx)
    # The named receiver need not be a standard container. Resolve each
    # hidden method result independently through its first MIR operand.
    headers={}
    for mid,i in c["marks"]["elements"]:
        m=c["marks"]["list"][i]
        if m["kind"]=="Header":
            col=m["on"]["Column"]
            for place in col["places"]:headers[col["body"],address(place)]=mid
    selected=set()
    for b in c["rustc"]:
        access,addresses,operands=inputs(b)
        for out,e in access.items():
            if "Index" not in e["callee"] or b["blocks"][e["at"][0]].get("call_source")!="OverloadedOperator":
                continue
            ref=inventory[b["body"],key(e["place"])][0]
            if ref[1]:continue
            target=re.sub(r"^&(?:'\S+\s+)?(?:mut\s+)?","",e["type"])
            if target=="str" or target.startswith("[") and ";" not in target:continue
            receiver,_=origin(e,b,headers,access,addresses,operands)
            if receiver:selected.add(receiver)
    details={e.get("data-rv-id"):json.loads(e.get("data-rv-details"))["items"]
             for e in fromstring(page["timeline_panel"]).iter()
             if e.get("data-rv-kind")=="header" and e.get("data-rv-details")}
    counts=Counter(pages=1)
    errors=[]
    for mid,i in c["marks"]["elements"]:
        mark=c["marks"]["list"][i]
        if mark["kind"]!="Header":
            continue
        counts["headers"]+=1
        col=mark["on"]["Column"]
        p=col["places"][0]
        ref,index=inventory.get((col["body"],key(p)),(None,None))
        printed=details.get(mid,[])
        claims=page["claims"].get(mid,[])
        by_claim={j:printed[pos]["text"] for pos,ids in enumerate(c["bullets"].get(str(i),[])) for j in ids}
        # A field's existing ban can also come from a different place,
        # its parent. Check its delivery separately from the type query.
        required=[x["data"]["Rule"]["Declaration"] for _,part in mark["reason"]["parts"]
                  for x in part["causes"] if "Declaration" in x["data"].get("Rule",{})]
        stated=[x["claim"]["Declared"] for x in claims if "Declared" in x["claim"]]
        if required!=stated:
            errors.append(["declaration link",mid,required,stated])
        present=defaultdict(list)
        for j,claim in enumerate(claims):
            entry=claim["claim"]
            if "Declared" not in entry:continue
            args=entry["Declared"]
            rule=args["rule"]
            if not isinstance(rule,dict):continue
            r=next(iter(rule))
            if r not in ("ImmutableReference","BehindReference","ThroughIndex"):continue
            what=args["what"]
            if what.get("place")!=p:
                counts["rule through parent"]+=1
                if r=="BehindReference" and not by_claim.get(j,"").endswith(
                        f" can’t be moved out through {what['text']}."):
                    errors.append(["wording",mid,r,by_claim.get(j),what])
                continue
            holder=what["text"]
            subject=holder[:1].upper()+holder[1:] if holder.startswith(("the ","what ")) else holder
            text=by_claim.get(j,"")
            if r=="ImmutableReference":
                target=rule[r]["target"]
                if target.get("place")!=p or target["text"]!=f"what {holder} points to":
                    errors.append(["other target",mid,r,holder,target])
                copy=rule[r].get("pointee_copy")
                if not ref or copy is not ref[1]:
                    errors.append(["target Copy",mid,ref,rule[r]])
                if copy is False:
                    present["BehindReference"].append(j)
                    counts["joined restrictions"]+=1
                # Predict all three rights from the compiler inventory,
                # even if both the drawing and the claim give a wrong answer.
                ending=(" or borrow it mutably." if ref and ref[1] else
                        ", borrow it mutably or move it out.")
                if text!=f"{subject} is an immutable reference, so you can’t reassign what {holder} points to"+ending:
                    errors.append(["wording",mid,r,text,holder])
            if r=="BehindReference":
                target=rule[r]["target"]
                if target.get("place")!=p:
                    counts["other move target"]+=1
                    continue
                if target["text"]!=f"what {holder} points to" or text!=f"What {holder} points to can’t be moved out through {holder}.":
                    errors.append(["wording",mid,r,text,holder,target])
            if r=="ThroughIndex" and (rule[r].get("index")!="i" or
                    text!=f"{subject}[i] can’t be moved out of {holder}."):
                errors.append(["wording",mid,r,text,holder])
            present[r].append(j)
        expected={"ImmutableReference":bool(ref and ref[0]=="shared"),
                  "BehindReference":bool(ref and not ref[1]),
                  "ThroughIndex":bool(index and not index[1]) or mid in selected}
        if mid in selected:
            counts["selected noncopy"]+=1
            counts["through operation only"]+=not index
        for info in (ref,index):
            if info:
                counts[info[0]+(" Copy" if info[1] else " noncopy")]+=1
                counts["projections"]+=bool(p["projection"])
        counts["both required"]+=expected["BehindReference"] and expected["ThroughIndex"]
        for r,need in expected.items():
            if need:counts["required "+r]+=1
            if not valid(r,need,present):
                issue=("missing " if not present[r] else "wrong ")+r
                counts[issue]+=1
                errors.append([issue,mid,col["body"],p,ref,index,present[r]])
            elif need:
                assert not valid(r,need,{r:[]})
                counts["refused omission "+r]+=1
            elif (index if r=="ThroughIndex" else ref):
                assert not valid(r,need,{r:[0]})
                counts["refused extra "+r]+=1
    for r in ("BehindReference","ThroughIndex","ImmutableReference"):
        counts["pages missing "+r]+=bool(counts["missing "+r])
    counts["pages with errors"]+=bool(errors)
    return counts,errors


def plant(root):
    """Remove a real claim, change its place, double it or change only the SVG."""
    for f in sorted((root/"pages").glob("*.json.gz")):
        page=json.load(gzip.open(f))
        assert not examine(page)[1]
        for mid,claims in page["claims"].items():
            for j,claim in enumerate(claims):
                if not isinstance(claim["claim"],dict):continue
                args=claim["claim"].get("Declared")
                if args is None or not isinstance(args["rule"],dict):continue
                r=next(iter(args["rule"]))
                if r not in ("BehindReference","ImmutableReference","ThroughIndex"):continue
                parent=r=="BehindReference" and args["rule"][r]["target"].get("place")!=args["what"].get("place")
                def refused(why):
                    _,issues=examine(page)
                    expect="declaration link" if parent and why!="wording" else why
                    assert any(e[:2]==[expect,mid] for e in issues),(f,mid,expect,issues[:1])
                    yield "parent "+r if parent else r,why
                claims[j]={"claim":{}}
                yield from refused("missing "+r)
                claims[j]=claim
                claims.append(claim)
                yield from refused("wrong "+r)
                claims.pop()
                place=args["what"]["place"]
                args["what"]["place"]={"local":123456,"projection":[]}
                yield from refused("missing "+r)
                args["what"]["place"]=place
                html=page["timeline_panel"]
                keyword={"BehindReference":"can’t be moved out through",
                         "ImmutableReference":"is an immutable reference",
                         "ThroughIndex":"can’t be moved out of"}[r]
                page["timeline_panel"]=html.replace(keyword,"can be moved")
                yield from refused("wording")
                page["timeline_panel"]=html
                if r=="ImmutableReference":
                    x=args["rule"][r]
                    copies=x["pointee_copy"]
                    x["pointee_copy"]=not copies
                    yield from refused("target Copy")
                    x["pointee_copy"]=copies
                    for key in ["reassign what","borrow it mutably"]+([] if copies else ["move it out"]):
                        page["timeline_panel"]=html.replace(key,"permitted")
                        yield from refused("wording")
                        page["timeline_panel"]=html
        assert not examine(page)[1]


def run(root):
    files=sorted((root/"pages").glob("*.json.gz"))
    totals=Counter()
    problems=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for file,(s,rows) in zip(files,pool.map(inspect,files,chunksize=8),strict=True):
            totals.update(s)
            problems.extend([[file.name,*x] for x in rows])
    totals["errors"]=len(problems)
    (root/"header-targets.json").write_text(json.dumps(totals,sort_keys=True,indent=1)+"\n")
    with gzip.GzipFile(root/"header-targets.json.gz","wb",mtime=0) as f:
        f.write(json.dumps(problems,ensure_ascii=False).encode())
    print(root.name,totals["headers"],totals["pages with errors"],Counter(r[1] for r in problems),flush=True)
    return bool(problems) or not files


if __name__=="__main__":
    base=Path(sys.argv[1])
    if "--plant" in sys.argv:
        counts=Counter(plant(base))
        print("planted",sum(counts.values()),counts)
        assert counts
    else:
        sys.exit(run(base))
