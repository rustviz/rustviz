"""Compare pointer observations while keeping every geometry and every
unaffected attribute. Track words and compiler witnesses even when a
notice moves to a previously silent dot or splits over two exits.
"""
from read import *
from collections import Counter,defaultdict
import csv,runpy,re
from concurrent.futures import ProcessPoolExecutor
lib=runpy.run_path(str(Path(__file__).parent/"panic-delta.py"))
old,new=sys.argv[1:3]
B=lib["B"]

def ident(doc,record):
    r=lib["proof"](record,doc["audit"]["records"])
    fact=r["fact"]
    # Keep a component echo distinct from its owner even if both use
    # the identical MIR occurrence. Never charge an owner for a field.
    link=record["fact"].get("label",{}).get("Related",{})
    if link.get("component"):
        fact=dict(kind="field end",component=link["component"],parent=fact)
    witness=r["witness"]
    keys=[witness]
    if fact["kind"]=="StorageEnd" and witness.startswith("Union("):
        keys=re.findall(r"Point\(At\(bb\d+\[\d+\]\)\)",witness)
        assert len(set(keys))==len(keys)>1 and witness=="Union(["+", ".join(keys)+"])",witness
    for w in keys:
        yield (r["body"],w,json.dumps(fact,sort_keys=True,ensure_ascii=False))

def stems(doc,m):
    return {k for q in m["proof"] for k in ident(doc,q)}

def at(doc,marks):
    proofs=defaultdict(list)
    hits=set()
    for p in marks.values():
        for k in stems(doc,p):
            proofs[k].append(p["id"])
            if p["hit"]:
                hits.add(k)
    return proofs,hits

def tag(k):
    return "b%d %s %s"%(k[0],k[1],json.loads(k[2])["kind"])

def one(args):
    prefix,name=args
    suite=prefix[:-1] or (name.parts[0] if name.parts[0] in ('book','combos') else "corpus")
    tags=[prefix+x for x in [old,new]]
    hits=[get(B/("hit-"+s)/name) for s in tags]
    stats=Counter({(suite,"inputs"):1})
    if hits[0]['hash']==hits[1]['hash']:
        assert hits[0]["list"]==hits[1]["list"]
        return stats,[],[]
    docs=[get(B/s/name) for s in tags]
    assert docs[0]["code_panel"]==docs[1]["code_panel"]
    records=[lib["index"](d,h,shared=True) for d,h in zip(docs,hits,strict=True)]
    a,c=records
    assert [k for k in a if k in c]==[k for k in c if k in a],str(name)
    stats[suite,"same geometry"]+=len(a.keys()&c.keys())
    facts,reach=zip(*(at(d,m) for d,m in zip(docs,records)))
    lines=[]
    changes=[]
    for k in dict.fromkeys([*a,*c]):
        mark=(a.get(k) or c[k])
        empty=dict(at=None,id=None,hit=0,proof=[],words=["",""])
        p,r=a.get(k,empty),c.get(k,empty)
        if k in a and k in c and p["id"]!=r["id"]:
            stats[suite,"renumbered"]+=1
        u,v=[stems(d,m) for d,m in zip(docs,(p,r))]
        if k not in c:
            why="removed"
            # Compare full geometry except for the numerical suffix of
            # an emitted occurrence. A synthetic dot can disappear only
            # if every fact it held has another real destination.
            if not (re.search(r':dot:scope_end#occ-\d+-\d+$',p["id"]) and u and
                    u<=facts[1].keys() and (not p["hit"] or u<=reach[1])):
                stats[suite,"unexplained removal"]+=1
        elif k not in a:
            why="new element"
        elif (p["words"],p["hit"],u)==(r["words"],r["hit"],v):continue
        elif not p["words"][0]: why="newly worded"
        elif not r["words"][0]:
            why="silenced"
            if not (u and u<=facts[1].keys() and (not p["hit"] or u<=reach[1])):
                stats[suite,"unexplained silence"]+=1
        elif p["words"]!=r["words"]:why="words"
        elif p["hit"]!=r["hit"]:why="reach only"
        else:why="proof only"
        stats[suite,why]+=1
        if p["hit"]!=r["hit"]:stats[suite,"reach gain" if r["hit"] else "reach loss"]+=1
        moves=[]
        for diff,slot,key in ((u-v,1,"to"),(v-u,0,"from")):
            for proof in sorted(diff):
                other=facts[slot].get(proof,[])
                moves.append(tag(proof)+" "+key+" "+" ".join(other))
                if other:stats[suite,"reassigned "+key]+=1
        lines.append([suite,str(name)[:-2],why,mark["at"],mark["id"],p["hit"],r["hit"]," | ".join(moves),
                       *p["words"],*r["words"]])
    for src,dst,kind in ((0,1,"lost"),(1,0,"gained")):
        for k in sorted((facts[src].keys()-facts[dst].keys())|(reach[src]-reach[dst])):
            state=("proof" if k not in facts[dst] else "hit")+" "+kind
            stats[suite,state]+=1
            changes.append([suite,str(name)[:-2],state,*k,",".join(facts[src][k]),int(k in reach[src])])
    if lines:stats[suite,"programs with differences"]+=1
    return stats,lines,changes

if __name__=="__main__":
    jobs=[]
    prefixes=sys.argv[4:] or ("","examples-","generated-")
    out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    out.writerow("suite program change node mark old_hit hit details old_explain old_brief explain brief".split())
    for prefix in prefixes:
        a,b=[[p.relative_to(B/(prefix+s)) for p in files(prefix+s)] for s in [old,new]]
        assert a==b and a
        jobs.extend((prefix,name) for name in a)
    counts=Counter()
    with Path(sys.argv[3]).open("w") as changes, ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        extra=csv.writer(changes,delimiter="\t",lineterminator="\n")
        extra.writerow("suite program change body witness fact marks hit".split())
        for st,rows,diff in pool.map(one,jobs,chunksize=4):
            counts.update(st)
            out.writerows(rows)
            extra.writerows(diff)
    print(counts,file=sys.stderr)
    if any(v for (_,k),v in counts.items() if k.endswith("lost") or k in ("new element","unexplained removal","unexplained silence")):
        raise SystemExit(1)
