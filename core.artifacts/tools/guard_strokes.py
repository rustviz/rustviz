"""Check the compiler storage used by a tentative binding.

The straight-storage and dot ordering screens retain their original answers.
For each flagged gap, require an active loan into that binding's own guard
pointer on the actual entrance. For each apparent inversion between an
earlier evaluation and the next guard, require a separate earlier issue
and a later use of the same source operand in the second attempt.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys

sys.path.insert(0,str(Path(__file__).parent))
from guard_bindings import expected, valid
from dot_steps import Graph


def inspect(job):
    file,flags,reversed_steps=job
    page=json.load(gzip.open(file))
    c=page["checks"]
    stats=Counter(pages=1)
    errors=[]
    raw={b["body"]:b for b in c["rustc"] if any(v["guard_ref"] for v in b["vars"])}
    witnesses={w["body"]:w for w in c["witnesses"]}
    marks=c["marks"]
    ids=dict(marks["elements"])
    expected_at={}
    issue={}
    showing=set()
    obligations=set()
    for b,t in raw.items():
        w=witnesses[b]
        guards=expected(t,Counter(),errors)
        issue[b]=guards
        loans={v["loan"]:v for v in guards.values() if v["loan"]!=None}
        for lo,hi,points,ways,_ in w["cuts"]:
            for way in ways:
                n=w["edges"][way][1]
                if n not in points:continue
                for k in w["active"][way]:
                    if k not in loans:continue
                    v=loans[k]
                    for row in range(lo,hi+1):
                        key=b,v["binding"],row,n
                        expected_at[key]=v
                        obligations.add(key)
    for mid,i in ids.items():
        m=marks["list"][i]
        if m["body"] not in raw:continue
        for j,word in enumerate(page["claims"].get(mid,[])):
            if "Guard" not in word["claim"]:continue
            claim=word["claim"]["Guard"]
            for p,k in c["steps"][str(i)][j]:
                b,part=m["reason"]["parts"][p]
                cause=part["causes"][k]
                at=cause["at"]
                if "Line" in cause["fact"]:
                    s=cause["fact"]["Line"][0]
                    lo,hi=cause["interval"]
                    for row in range(lo+1,hi+1):
                        key=b,s,row,at
                        v=expected_at.get(key)
                        if v:
                            if not valid(v,claim):errors.append(["bad rule",mid,key])
                            if "partial_privilege" not in mid:errors.append(["stroke",mid,key])
                            if key in showing:errors.append(["duplicate",mid,key])
                            showing.add(key)
                        elif claim.get("read_only"):
                            errors.append(["extra",mid,key])
                if "Issue" in cause["fact"]:
                    w=witnesses[b]
                    v=issue[b][tuple(w["locations"][at])]
                    orig=w["places"][at]
                    stats["issues"]+=1
                    if cause["piece"]!=orig[0]:
                        stats["other range"]+=1
                        if cause["piece"]!=orig[4]:
                            errors.append(["range",mid,b,at,cause["piece"],orig])
    for key in sorted(obligations-showing):
        errors.append(["no restriction",key])
    stats["entrances"]=len(obligations)
    stats["visible"]=len(showing)
    for why,b,s,row,_,n,parts in flags:
        if not why.startswith("error"):continue
        stats["storage flags"]+=1
        key=b,s,row,n
        if key not in showing:
            errors.append(["unexplained",why,key])
            continue
        v=expected_at[key]
        w=witnesses[b]
        proof=[e for e in raw[b]["events"] if e["k"]=="Assignment" and e["op"]=="Ref" and
               e["place"]["local"]==v["pointer"] and tuple(e["at"]) in issue[b]]
        if not proof or v["binding"]==v["pointer"]:
            errors.append(["no guard storage",why,key])
            continue
        stats["backed by active pointer"]+=1
    for item in reversed_steps:
        if item["status"]!="backward" or item["actions"]!=["Lend","State"]:
            continue
        b=item["body"]
        w=witnesses[b]
        mid=item["mark"]
        i=ids[mid]
        part,later,early=item["indices"]
        reasons=marks["list"][i]["reason"]["parts"][part][1]["causes"]
        location=lambda j:tuple(w["locations"][reasons[j]["at"]])
        start=location(early)
        guard=issue[b].get(start)
        if not guard:continue
        use=location(later)
        indices=c["steps"][str(i)]
        a,z=item["positions"]
        for mode in ("targets","checked_targets"):
            g=Graph(raw[b],mode)
            def own(j):
                return issue[b].get(location(j),{}).get("pointer")==guard["pointer"]
            before=[k for p,k in indices[z] if p==part and own(k) and g.follows(location(k),use)]
            after=[k for p,k in indices[a] if p==part and g.follows(start,location(k)) and
                   reasons[k]["piece"]==reasons[later]["piece"]]
            if not before or not after or a<=z or not g.follows(use,start):
                errors.append(["attempt",mid,use,start,before,after,mode])
            else:
                stats["ordered on each attempt "+mode]+=1
    return stats,errors


def run(root):
    flags=json.load(gzip.open(root/"entrances.json.gz"))
    reverse=json.load(gzip.open(root/"dot-steps.issues.json.gz"))
    jobs=[(p,flags.get(p.name[:-8],[]),reverse.get(p.name[:-8],[])) for p in sorted((root/"pages").glob("*.json.gz"))]
    stats=Counter()
    issues=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for (f,_,_),(counts,errors) in zip(jobs,pool.map(inspect,jobs,chunksize=4),strict=True):
            stats.update(counts)
            issues.extend([[f.name,*r] for r in errors])
    stats["errors"]=len(issues)
    (root/"guard-strokes.json").write_text(json.dumps(dict(stats=stats,issues=issues),indent=1)+"\n")
    print(root.name,stats,Counter(r[1] for r in issues))
    return not jobs or bool(issues)


if __name__=="__main__":
    sys.exit(run(Path(sys.argv[1])))
