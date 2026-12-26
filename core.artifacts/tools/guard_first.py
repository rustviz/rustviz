"""Separate a use through the implicit guard reference from use of an old value.

Input from dot_reading.py. For each early use recover the access from
rustc. Require an earlier input on a path to that access. The access in
an accepted program witnesses that a value is already available there.
For guards also require a matching original name, the reference assignment
and a separate projection through that reference.
"""
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys
sys.path.insert(0,str(Path(__file__).parent))
from guard_identity import linked
from dot_steps import Graph
from dot_reading import places, tag


def one(job):
    file,cases=job
    doc=json.load(gzip.open(file))
    checks=doc["checks"]
    marks=checks["marks"]
    ids=dict(marks["elements"])
    bodies={b["body"]:b for b in checks["rustc"]}
    points={w["body"]:w["locations"] for w in checks["witnesses"]}
    graphs={}
    results=[]
    for r in cases:
        mid=r["mark"]
        i=ids[mid]
        mark=marks["list"][i]
        ps=r["places"]
        b=mark["on"]["Column"]["body"]
        raw=bodies[b]
        if b not in graphs:
            graphs[b]=Graph(raw,"targets")
        g=graphs[b]
        steps=checks["steps"][str(i)]
        groups=checks["bullets"][str(i)]
        uses=[]
        for js in groups[:r["position"]]:
            j=js[0]
            claim=doc["claims"][mid][j]
            if tag(claim) not in ("Moves","CopiedTo","Reads","BorrowMade","Reserved","Guard","Changes",
                                   "ChangesThrough","RawPointer","CopiedIntoNew"):
                continue
            here=[p for p in places(claim["claim"]) if p in ps]
            if not here:
                continue
            for part,k in steps[j]:
                body,causes=mark["reason"]["parts"][part]
                if b!=body:
                    continue
                at=points[body][causes["causes"][k]["at"]]
                for u in raw["events"]:
                    if u["at"]!=at or u.get("place") not in here or u["k"] in ("Assignment","LoanEnd","CallResult"):
                        continue
                    p=u["place"]
                    v=raw["vars"][p["local"]]
                    incoming=[e for e in raw["events"] if (e.get("place") or {}).get("local")==p["local"] and
                              e["k"] in ("Assignment","CallResult","Parameter") and
                              p["projection"][:len(e["place"]["projection"])]==e["place"]["projection"] and
                              g.follows(e["at"],at)]
                    if v["guard_ref"]:
                        category="guard"
                        matches=[e for e in incoming if e.get("op")=="Ref"]
                        if not matches or not any(linked(raw["vars"],p,alias) for alias in ps):
                            continue
                    elif v["arg"]:
                        category="parameter"
                        matches=[]
                    elif incoming:
                        category="existing binding"
                        matches=incoming
                    else:
                        continue
                    uses.append(dict(kind=category,at=at,local=p["local"],op=u["k"],
                                     earlier=[e["at"] for e in matches]))
        label=("guard" if r["guard_use"] else "ordinary")
        ok=any((u["kind"]=="guard")==r["guard_use"] for u in uses)
        results.append(dict(program=r["program"],mark=mid,changed=bool(r["previous"]),
                            guard=r["guard_use"],copy=r["copy"],kind=label,proofs=uses,ok=ok))
    return results


def run(root):
    rows=json.load(gzip.open(root/"dot-reading.json.gz"))
    jobs=defaultdict(list)
    for r in rows:
        if r["kind"]=="preceding use":
            jobs[root/"pages"/(r["program"]+".json.gz")].append(r)
    results=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for part in pool.map(one,jobs.items(),chunksize=8):
            results.extend(part)
    stats=Counter()
    for r in results:
        kind=r["kind"]
        if r["guard"]:
            kind+=" copy" if r["copy"] else " noncopy"
        stats[kind]+=1
        if r["changed"]:
            stats[kind+" changed"]+=1
        if not r["ok"]:
            stats[kind+" review"]+=1
            if r["changed"]:
                stats[kind+" changed review"]+=1
    out=dict(counts=stats,missed=[r for r in results if not r["ok"]])
    print(root.name,len(results),stats,flush=True)
    (root/"guard-first.json").write_text(json.dumps(out,indent=2)+"\n")
    with gzip.GzipFile(root/"guard-first.json.gz","wb",mtime=0) as f:
        f.write(json.dumps(results,ensure_ascii=False).encode())
    return bool(out["missed"])


if __name__=="__main__":
    sys.exit(run(Path(sys.argv[1])))
