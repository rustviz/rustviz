"""Account for panel and pointer changes separately."""
from read import *
from collections import Counter
import re,hashlib,csv,multiprocessing
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['RUNDIR'])/'big'
left,right=sys.argv[1:3]

def explain(q,r):
    assert r["phrase"] in ("VectorReborrow","VectorElement"),(q,r)
    assert "of the new vector" in q["explain"] and "of the new vector" in q["brief"]
    x=q["fact"]["delivery"]
    y=r["fact"]["delivery"]
    assert x["source_side"] and x["origin"]==y["origin"] and x["read"]==y["read"]
    assert x["components"]==y["components"] and x["destination"]==y["destination"]
    parcel=y["parcel"]["Vector"]
    assert {k:v for k,v in parcel.items() if k!="reborrow_input"}==x["parcel"]["Vector"]
    assert parcel["reborrow_input"]["projection"]==["deref"]
    assert q["route"]==r["route"]
    return "vector "+("reborrow" if r["phrase"]=="VectorReborrow" else "element")
def sha(s):
    return hashlib.sha256(s.encode()).hexdigest()
def read_mode(k,rel):
    d=get(B/k/rel)
    h=get(B/('hit-'+k)/rel)
    assert sha(d["timeline_panel"])==h['hash'],k
    return d,h
def check(p):
    family,rel=p
    name=str(rel)[:-2]
    (u,a),(v,b)=(read_mode(family+k,rel) for k in (left,right))
    stats=Counter(files=1)
    lines=[]
    if u["timeline_panel"]!=v["timeline_panel"] or u['code_panel']!=v['code_panel']:
        stats["panel"]=1
        def group(d):
            out=collections.defaultdict(list)
            for r in d['audit']['records']:
                out[r["body"],r["witness"],r["fact"]["kind"],r["mark"]].append(r)
            return out
        old,new=group(u),group(v)
        for key in sorted(old.keys()|new.keys(),key=str):
            for x,y in zip(old[key],new[key],strict=True):
                if (x['explain'],x['brief'])==(y['explain'],y['brief']):continue
                why=explain(x,y)
                stats[why]+=1
                lines.append([name,"record",*key,why,x["explain"],y["explain"],x["brief"],y["brief"],y.get("evidence","")])
        if not lines:stats["metadata only"]+=1
    for (i,x),(j,y) in zip(a["list"],b["list"],strict=True):
        assert i==j and x["id"]==y["id"] and bool(x.get("hit"))==bool(y.get("hit")),(name,i,j,x,y)
        if x['words']==y['words']:continue
        assert all(y['words'])
        stats["hover program"]=1
        assert "Rust reborrows" in y["words"][0] and "reborrow of " in y["words"][1],(name,x,y)
        why="same slot described once with reborrow"
        stats[why]+=1
        lines.append([name,"reachable" if x.get("hit") else "overlay","","","",x["id"],why,
            x["words"][0],y["words"][0],x["words"][1],y["words"][1],""])
    return stats,lines
if __name__=='__main__':
    jobs=[(base,f.relative_to(B/(base+left)))for base in ("","examples-","generated-")for f in files(base+left)]
    c=Counter()
    w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    w.writerow(["program","view","body","cut","kind","mark","reason","explain before","explain after","brief before","brief after","proof"])
    with ProcessPoolExecutor(int(os.environ.get('JOBS',3)),mp_context=multiprocessing.get_context("fork")) as pool:
        for stats,lines in pool.map(check,jobs,chunksize=5):
            w.writerows(lines)
            c.update(stats)
    print(c,file=sys.stderr)
