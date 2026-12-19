"""Pair the underlying compiler occurrences of the changed subjects.
Join only by body, fact identity, witness and side. Keep the outgoing
stroke and all mark geometry in the separate per-target delta."""
from read import *
from collections import defaultdict,Counter
import csv,re,runpy
from concurrent.futures import ProcessPoolExecutor
old,new,basename=sys.argv[1:4]
B=Path(os.environ["RUNDIR"])/"big"
differ=runpy.run_path(str(Path(__file__).parent/"jump-delta.py"))
items=defaultdict(list)
for e in csv.DictReader((B/(basename+"-delta.tsv")).open(),delimiter="\t"):
    items[(e["suite"],e["program"])].append(e)

def ident(r):
    v=r["fact"]
    return v["kind"]+("/"+next(iter(v["label"])) if v["kind"]=="Caption" else "")
def records(d):
    out=defaultdict(list)
    for r in d["audit"]["records"]:
        for k in differ["ident"](d,r):
            out[k,ident(r)].append(r)
    return out
def common(e,s):
    t=e[s].encode()
    if seg:=e["qualifier" if s=="explain" else "brief_qualifier"]:
        offset=e["range" if s=="explain" else "brief_range"][0]
        a,z=(x-offset for x in seg)
        if z<=0:
            return t.decode().strip()
        assert 0<=a<z<=len(t)
        t=t[:a]+t[z:]
    return t.decode().strip()
def cue(r):
    v=r.get("cue") or {}
    return next(iter(v),"-") if type(v)==dict else v
def label(r):
    return r.get("label") or ""
def normal(m):
    return re.sub(r"(#occ-\d+-)\d+$",r"\1",m)
def changed(t):
    return normal(t["mark"]),t["explain"],t["brief"]

def pair(records,others):
    matches=list(others)
    saved=[]
    for r in records:
        same=next((q for q in matches if changed(q)==changed(r)),None)
        if same:
            matches.remove(same)
        else:
            saved.append(r)
    now=[]
    for r in saved:
        if matches:
            q=max(matches,key=lambda u:(
                normal(r["mark"])==normal(u["mark"]),r["role"]==u["role"],
                r["home"]==u["home"]))
            matches.remove(q)
            now.append((r,q))
        else:now.append((r,None))
    return now+[(None,q) for q in matches]

def examine(job):
    suite,program=job
    prefix="generated-" if suite=="generated" else ""
    a,z=[get(B/(prefix+s)/(program+".z")) for s in (old,new)]
    left,right=map(records,(a,z))
    assert left.keys()<=right.keys(),(program,len(left.keys()-right.keys()))
    rows=[]
    for key in dict.fromkeys([*left,*right]):
        for p,q in pair(left.get(key,[]),right.get(key,[])):
            rows.append((key,p,q))
    return suite,program,rows

def explain(k,p,q):
    why=set()
    assert q is not None
    if p is None:
        assert ident(q) in ("Caption/Related","CopyBehavior")
        if ident(q)=="CopyBehavior":
            assert cue(q) in ("Question","Evaluated")
            why.add("Copy trait now has a named path")
        else:
            why.add("same effect also stated at its related mark")
        return why
    if normal(p["mark"])!=normal(q["mark"]):
        assert ident(q)=="StorageEnd", (p["mark"],q["mark"],ident(q))
        why.add("move end from result span to lexical exit")
    if q["witness"].startswith("Union(") and not p["witness"].startswith("Union("):
        assert ident(q)=="StorageEnd"
        why.add("one end covers both arrivals")
    if ident(q)=="Caption/Related":
        for style in ("explain","brief"):
            old=p[style].removeprefix("On this path, ")
            assert q[style].endswith(old), (p[style],q[style])
        why.add("related mark names the same selected path")
    elif not all(common(p,style).lower()==common(q,style).lower() for style in ("explain","brief")):
        if ident(q)=="StorageEnd":
            assert q["explain"] in ("x goes out of scope","on both paths.")
            why.add("two end proofs share one sentence")
        else:
            assert (common(p,"explain"),common(q,"explain")) in (
                ("s owns a String from String::from again after the move. This write runs no destructor for s.",
                 "s again owns a String from String::from. This write runs no destructor for s."),
                ("s’s resource has moved into take_gen. You can’t use s until you assign it a new value.",
                 "s’s resource has moved into take_gen. You can’t use s until reassignment."))
            assert common(p,"brief")==common(q,"brief")
            why.add("compact reinitialization wording after longer condition")
    if cue(q)=="Question":
        why.add("name the tested ? and result")
    elif cue(q)=="Evaluated":
        why.add("state the evaluated condition or guard")
    elif cue(q)=="FailedChain":
        why.add("name failure of a later let-chain test")
    elif "?" in label(q) and p["arm"]!=q["arm"] and ident(q)=="Handoff":
        why.add("delivery requires the last successful ?")
    elif "?" in label(q) and label(p)!=label(q):
        why.add("name the sequence of ? tests" if cue(q)=="All" else "select the successful ? path")
    elif label(p)=="On this path, " and not label(q) and "return at L" in q["explain"]:
        why.add("use the explicit return location")
    elif label(p)!=label(q) and ident(q)=="Handoff":
        assert label(q)=="When o.is_some() is false and matching Some, "
        why.add("qualify final write after extraction")
    elif label(p)==label(q) and label(q) and normal(p["mark"])==normal(q["mark"]):
        why.add("share the unchanged path heading on this mark")
    assert why,(p["mark"],q["mark"],p["explain"],q["explain"])
    return why

def compare_file(task):
    prefix,file=task
    paths=[B/(prefix+v)/file for v in (old,new)]
    left,right=paths
    for ext in [".map",".rustc"]:
        assert left.with_suffix(ext).read_bytes()==right.with_suffix(ext).read_bytes(),(file,ext)
    a,b=map(get,paths)
    assert a["code_panel"]==b["code_panel"]
    return a["timeline_panel"]!=b["timeline_panel"]

if __name__=="__main__":
    with ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        data=list(pool.map(examine,items,chunksize=4))
        if os.getenv("CHECK_INPUTS","1")=="1":
            changed=set()
            for prefix in ("","examples-","generated-"):
                left,right=[[f.relative_to(B/(prefix+v)) for f in files(prefix+v)] for v in (old,new)]
                assert left==right and left
                for path,test in zip(left,pool.map(compare_file,[(prefix,r) for r in left],chunksize=10),strict=True):
                    if test:changed.add(str(path)[:-2])
                print("maps, raw exports, code panels checked",prefix or "main",len(left),file=sys.stderr)
            assert changed=={name for _,name in items}
    reasons=Counter()
    counts=Counter()
    table=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    table.writerow("suite program changed_targets removed_dots moved_ends changed_reachable_before changed_reachable_after reason".split())
    with (B/(basename+"-effects.tsv")).open("w") as f:
        w=csv.writer(f,delimiter="\t",lineterminator="\n")
        w.writerow("program body witness kind before_mark after_mark before_arm after_arm before_label after_label new_proof why before_explain after_explain before_brief after_brief".split())
        for s,name,rows in data:
            why=set()
            moved=set()
            for k,p,q in rows:
                tags=explain(k,p,q)
                why.update(tags)
                if p and normal(p["mark"])!=normal(q["mark"]):
                    moved.add((k[0][0],k[0][1]))
                r=p or {}
                desc=q.get("cue")
                w.writerow([name,k[0][0],k[0][1],k[1],r.get("mark"),q["mark"],r.get("arm"),q["arm"],
                            label(r),label(q),json.dumps(desc,ensure_ascii=False,separators=(",",":")),
                            " / ".join(sorted(tags)),r.get("explain"),q["explain"],r.get("brief"),q["brief"]])
            marks=items[s,name]
            removed=sum(m["change"]=="removed" for m in marks)
            if removed:why.add("eliminate duplicate scope dot after relocation")
            assert why,name
            counts[s,"files"]+=1
            counts[s,"marks"]+=len(marks)
            counts[s,"removed"]+=removed
            reasons.update(why)
            table.writerow([s,name,len(marks),removed,len(moved),
                *[sum(int(m[a]) for m in marks) for a in ("old_hit","hit")]," / ".join(sorted(why))])
    print(dict(counts),dict(reasons),file=sys.stderr)
