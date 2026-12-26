"""Reconcile every rustc guard pointer with the restriction at the binding.

Use only the raw alias, original name/span and store to predict the new
dot. Count every issue, including distinct inputs of or-patterns. A hidden
compiler pointer may not replace the named binding as subject.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys

sys.path.insert(0,str(Path(__file__).parent))
from guard_identity import linked
from dot_reading import places,tag


def expected(raw,stats,errors):
    vars=raw["vars"]
    stores=defaultdict(list)
    for e in raw["events"]:
        if e["k"]=="Borrow" and e.get("store"):
            stores[e["store"]["local"]].append(e)
    result={}
    for s,v in enumerate(vars):
        if not v["guard_ref"]:
            continue
        stats["guard pointers"]+=1
        aliases=[i for i,r in enumerate(vars) if v.get("names") and r.get("names") and linked(vars,dict(local=s,projection=["deref"]),dict(local=i,projection=[]))]
        if len(aliases)!=1:
            errors.append(["binding",raw["body"],s,aliases])
            continue
        bound=aliases[0]
        copy=vars[bound]["copy_type"]
        stats["copy" if copy else "noncopy"]+=1
        stats["multiple issues"]+=len(stores[s])>1
        if not stores[s]:
            errors.append(["no input",raw["body"],s])
        for e in stores[s]:
            if e.get("loan")==None:
                stats["outside BorrowSet"]+=1
            stats["issues"]+=1
            stats["already held"]+=e["place"]["local"]==bound
            result[tuple(e["at"])]=dict(binding=bound,pointer=s,copy=copy,loan=e.get("loan"))
    return result


def valid(entry,claim):
    what=claim.get("what",{}).get("place")
    return what==dict(local=entry["binding"],projection=[]) and claim.get("read_only",False)!=entry["copy"]


def inspect(file):
    page=json.load(gzip.open(file))
    checks=page["checks"]
    stats=Counter(pages=1)
    cases=[]
    truth={}
    for raw in checks["rustc"]:
        if any(v["guard_ref"] for v in raw["vars"]):
            truth[raw["body"]]=expected(raw,stats,cases)
    if not truth:
        return stats,cases,[]
    stats["pages with guard names"]+=1
    points={w["body"]:w["locations"] for w in checks["witnesses"]}
    marks=checks["marks"]
    seen=set()
    for mid,i in marks["elements"]:
        mark=marks["list"][i]
        if mark["kind"]!="Dot":
            continue
        col=mark["on"].get("Column") if isinstance(mark.get("on"),dict) else {}
        if not col or col["body"] not in truth:
            continue
        body=col["body"]
        caption=page["claims"][mid]
        for pos,word in enumerate(caption):
            if tag(word)!="Guard":
                continue
            for p,k in checks["steps"][str(i)][pos]:
                b,part=mark["reason"]["parts"][p]
                cause=part["causes"][k]
                if "Issue" not in cause["fact"]:
                    stats["other guards"]+=1
                    continue
                key=tuple(points[b][cause["at"]])
                entry=truth.get(b,{}).get(key)
                stats["restrictions"]+=1
                if not entry or b!=body or not valid(entry,word["claim"]["Guard"]) or not any(
                    p["local"]==entry["binding"] and not p["projection"] for p in col["places"]):
                    cases.append(["wrong subject or permission",mid,b,key,entry,word])
                    continue
                if (b,key) in seen:
                    cases.append(["twice",b,key,mid])
                seen.add((b,key))
                wrong=dict(word["claim"]["Guard"],read_only=entry["copy"])
                assert not valid(entry,wrong)
                wrong=dict(word["claim"]["Guard"],what=dict(place=dict(local=entry["pointer"],projection=[])))
                assert not valid(entry,wrong)
                stats["refused changed permission"]+=1
                stats["refused pointer subject"]+=1
                for j,other in enumerate(caption):
                    if tag(other)=="Guard":
                        continue
                    if any(x["local"]==entry["pointer"] and x["projection"][:1]==["deref"] for x in places(other)):
                        stats["on same dot"]+=1
                        if j<pos:
                            cases.append(["late",b,key,mid,j,pos])
    for body,entries in truth.items():
        for key,entry in entries.items():
            if (body,key) not in seen:
                cases.append(["missing",body,key,entry])
    return stats,cases,[file.name]


def run(root):
    files=sorted((root/"pages").glob("*.json.gz"))
    total=Counter()
    issues=[]
    selection=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for file,(stats,cases,select) in zip(files,pool.map(inspect,files,chunksize=6),strict=True):
            total.update(stats)
            issues.extend([[file.name,*x] for x in cases])
            selection.extend(select)
    total["problems"]=len(issues)
    print(root.name,total,Counter(r[1] for r in issues),flush=True)
    (root/"guard-bindings.json").write_text(json.dumps(total,sort_keys=True,indent=1)+"\n")
    (root/"guard-names.json").write_text(json.dumps(selection,indent=1)+"\n")
    with gzip.GzipFile(root/"guard-bindings.json.gz","wb",mtime=0) as out:
        out.write(json.dumps(issues,ensure_ascii=False).encode())
    return bool(issues) or not files


if __name__=="__main__":
    sys.exit(run(Path(sys.argv[1])))
