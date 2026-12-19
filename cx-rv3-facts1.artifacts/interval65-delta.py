"""Release-to-release conservation test for the shared-dot changes only.

Compare all original proof records, all geometry, and every changed actual
hit, including duplicates layered over a blank dot on a different binding
or row. Refuse any removal without a unique, independently observed speaker.
The signed attachment changes stay in the log with their old pixel and words.
This diagnostic does not grant any compiler operation credit.
"""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import json,re,sys
from pathlib import Path

root = Path(os.environ["B"])
before, after = sys.argv[1:3]
collisions = {}
for r in map(json.loads,open(root/(before+"-centres.jsonl"))):
    group=r["group"]
    if r["distinct"] and r["borrowed"]:
        assert len(group)==2 and all(x["role"]=="dot" for x in group)
        original,=[x for x in group if x["original"][0]]
        copy,=[x for x in group if not x["original"][0]]
        assert original["text"]==original["original"]==copy["text"] and not copy["original"][1]
        key=Path(r["root"]).name,r["file"],copy["id"]
        assert key not in collisions
        collisions[key]=original["id"],r["point"]


def same(record):
    fixed=dict(record)
    if isinstance(fixed["evidence"],str):
        fixed["evidence"]=re.sub(r"\buser_code\[[0-9a-f]{4}\]", "user_code", fixed["evidence"])
    # The user crate disambiguator also appears inside DefId for local macros.
    # Keep the macro, DefIndex, filename, coordinates and hygiene context.
    if isinstance(fixed.get("expansion"),dict):
        expansion=fixed["expansion"]
        fixed["expansion"]=dict(expansion,expansion=re.sub(r"\buser_code\[[0-9a-f]{4}\]",
                                                "user_code",expansion["expansion"]))
    return {k:v for k,v in fixed.items() if k not in {
        "brief","brief_range","brief_qualifier","explain","label","qualifier","range",
        "before_dot"}}


def sentences(text):
    return Counter(re.split(r'(?<=\.)\s+|\n+',text))


def run(job):
    prefix, path=job
    name=str(path)[:-2]
    suite=prefix.rstrip('-') or (path.parts[0] if path.parts[0] in {"book","combos"} else "corpus")
    a,z=prefix+before,prefix+after
    panels=[get(root/t/path)for t in (a,z)]
    readings=[get(root/("hit-"+t)/path)for t in (a,z)]
    cnt=Counter(files=1)
    changes=[]
    assert (root/a/path.with_suffix('.rustc')).read_bytes()==(root/z/path.with_suffix('.rustc')).read_bytes(),name
    for data,view in zip(panels,readings):
        import hashlib
        assert hashlib.sha256(data["timeline_panel"].encode()).hexdigest()==view["hash"]
    raw=[p["audit"]["records"]for p in panels]
    revised=[]
    for x,y in zip(*raw,strict=True):
        if x.get("standalone")!=y.get("standalone"):
            assert all(a!=b and a==re.sub(r"the loop on L\d+ runs","the loop runs",b)
                       for a,b in zip(x["standalone"],y["standalone"],strict=True))
            changes.append(dict(suite=suite,program=name,reason="standalone heading",
                                mark=x["mark"],old=x["standalone"],new=y["standalone"]))
            x=dict(x,standalone=y["standalone"])
            cnt["standalone heading"]+=1
        if x["fact"]!=y["fact"] and "trait object" in y["explain"]:
            import copy
            old=copy.deepcopy(x)
            assert x["fact"]["kind"]==y["fact"]["kind"]=="Handoff"
            q,r=[w["fact"]["delivery"]["parcel"] for w in (x,y)]
            shared={"Cast":dict(boxed=False,target="a shared trait object reference")}
            boxed={"Cast":dict(boxed=True,target="a boxed trait object")}
            noun="an immutable trait object reference"
            assert (q==shared and r in ({"Cast":dict(boxed=False,target=noun)},{"Lifetime":dict(target=noun)})) or (
                    q==boxed and r=={"Lifetime":dict(target="a boxed trait object")})
            assert ("Lifetime" in r)==("Rust checks its lifetime." in y["explain"])
            changes.append(dict(suite=suite,program=name,reason="typed parcel",witness=x["witness"],
                                mark=x["mark"],old=x["fact"],new=y["fact"]))
            old["fact"]["delivery"]["parcel"]=r
            x=old
            cnt["typed parcel"]+=1
        elif x["fact"]!=y["fact"] and "Related" in y["fact"].get("label",{}):
            import copy
            old=copy.deepcopy(x)
            for key in ("explain","brief"):
                prev,next_heading=[rec["fact"]["label"]["Related"][key] for rec in (x,y)]
                assert prev!=next_heading and prev==re.sub(r"the loop on L\d+ runs","the loop runs",next_heading)
                old["fact"]["label"]["Related"][key]=next_heading
            changes.append(dict(suite=suite,program=name,reason="related heading",mark=x["mark"],
                                old=x["fact"],new=y["fact"]))
            x=old
            cnt["related heading"]+=1
        else:
            cnt["same fact"]+=1
        assert same(x)==same(y),(name,x["id"],[k for k in set(same(x))|set(same(y)) if x.get(k)!=y.get(k)])
        if "before_dot" in y:
            assert "before_dot" not in x and ":call:" in y["mark"]
            cnt["insertion plans"]+=1
        cnt["same original occurrence and attachment"]+=1
        if x["explain"]!=y["explain"] or x["brief"]!=y["brief"]:
            revised.append([x,y])
            changes.append(dict(program=name,suite=suite,reason="proof wording",mark=x["mark"],body=x["body"],
                        witness=x["witness"],fact=x["fact"],old=[x["explain"],x["brief"]],new=[y["explain"],y["brief"]]))
            cnt["proof wording"]+=1
    l,r=[dict(v["list"])for v in readings]
    assert not r.keys()-l.keys(),name
    transferred=set()
    for i in l.keys()-r.keys():
        old=l[i]
        k=(a,str(path),old["id"])
        other,point=collisions[k]
        j,=[j for j,w in r.items()if w["id"]==other]
        assert r[j]["words"]==l[j]["words"]==old["words"] and r[j].get("hit"),(name,j)
        assert all(q["mark"]!=old["id"] for records in raw for q in records)
        if old.get("hit"):
            assert not l[j].get("hit")
            transferred.add(j)
            kind="cross-binding hit restored to original"
        else:
            assert l[j].get("hit")
            kind="hidden duplicate across rows removed"
        cnt[kind]+=1
        changes.append(dict(program=name,suite=suite,reason=kind,mark=old["id"],old=old["words"],
                           new=r[j]["words"],source=other,centre=point,was=old.get("hit"),now=r[j]["hit"]))
    for i,new in r.items():
        old=l[i]
        cnt["paired targets"]+=1
        assert old["id"]==new["id"] and bool(new.get("hit"))==(bool(old.get("hit")) or i in transferred),(name,i,old,new)
        if new==old:continue
        if old.get("hit") and old.get("hit")!=new.get("hit"):
            cnt["position changed"]+=1
        if old["words"]==new["words"]:
            if i not in transferred and old!=new:
                changes.append(dict(program=name,suite=suite,reason="hit metadata",mark=old["id"],old=old,new=new))
                cnt["hit metadata"]+=1
            continue
        assert all(old["words"])and all(new["words"])
        reasons=set()
        for k,style in enumerate(("explain","brief")):
            want=old["words"][k]
            for x,y in revised:
                if x[style] not in want or y[style] not in new["words"][k]:continue
                if x[style]!=y[style]:
                    want=want.replace(x[style],y[style])
                    reasons.add("wording")
            assert sentences(want)==sentences(new["words"][k]),(name,old["id"],style,want,new["words"][k])
            if want!=new["words"][k]:reasons.add("order")
        assert reasons
        category=" and ".join(sorted(reasons))
        changes.append(dict(program=name,suite=suite,reason=category,mark=old["id"],old=old["words"],new=new["words"],
                            was=old.get("hit"),now=new.get("hit")))
        cnt[category]+=1
        cnt["reached words" if new.get("hit") else "hidden words"]+=1
    if changes:cnt["files changed"]+=1
    return suite,cnt,changes


if __name__=="__main__":
    jobs=[]
    for prefix in ('','examples-','generated-'):
        a,b=[[f.relative_to(root/(prefix+t))for f in files(prefix+t)]for t in (before,after)]
        assert a==b and a
        jobs.extend((prefix,p)for p in a)
    counts=defaultdict(Counter)
    with ProcessPoolExecutor(int(os.getenv("JOBS",4)))as pool:
        for suite,c,rows in pool.map(run,jobs,chunksize=3):
            counts[suite].update(c)
            for row in rows:print(json.dumps(row,ensure_ascii=False))
    for suite,c in sorted(counts.items()):print(suite,c,file=sys.stderr)
    assert sum(c['hidden duplicate across rows removed']+c['cross-binding hit restored to original']for c in counts.values())==len(collisions)
