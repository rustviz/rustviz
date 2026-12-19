"""Account for panel and pointer changes separately."""
from read import *
from collections import Counter
import re,hashlib,csv,multiprocessing
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['RUNDIR'])/'big'
left,right=sys.argv[1:3]

def explain(q,r):
    assert q["mark"]==r["mark"] and "reference" in q["explain"] and "reference" in q["brief"]
    assert "reborrow" in r["explain"] and "reborrow" in r["brief"]
    if r["fact"]["kind"]=="Caption":
        assert "Related" in r["fact"]["label"]
        return "related"
    assert q["fact"]==r["fact"] and q["fact"]["kind"]=="Store" and not q["fact"]["origin"]
    v=r["reborrow"]
    assert v["holder"]==r["fact"]["dest"] and r["route"]==q["route"]
    assert v["parent"]["region"]!=v["region"] and v["borrowed"]==dict(local=v["reference"]["local"],projection=["deref"])
    end=v["end"]
    if not end:
        assert v["parent"]["kind"]==v["kind"]=="Shared"
        return "immutable reborrow through immutable reference"
    assert end["index"]!=v["parent"]["index"] and v["parent"]["kind"]=="Mutable"
    if end["tracking_only"]:
        assert all("original borrow continues" in r[k]for k in ("explain","brief"))
        return v["kind"]+" reborrow through mutable reference, tracking ends"
    assert all("This reborrow ends here." in r[k]for k in ("explain","brief"))
    return "region exit"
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
        assert u["code_panel"]==v["code_panel"]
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
                lines.append([name,"record",*key,why,x["explain"],y["explain"],x["brief"],y["brief"],json.dumps(y.get("reborrow",y["fact"].get("label")),ensure_ascii=False,separators=(",",":"))])
        if not lines:stats["metadata only"]+=1
    for (i,x),(j,y) in zip(a["list"],b["list"],strict=True):
        assert i==j and x["id"]==y["id"] and bool(x.get("hit"))==bool(y.get("hit")),(name,i,j,x,y)
        if x['words']==y['words']:continue
        assert all(y['words'])
        stats["hover program"]=1
        assert all("reborrow" in w for w in y["words"]),(name,x,y)
        why="source, kind and checked duration"
        stats[why]+=1
        lines.append([name,"reachable" if x.get("hit") else "overlay","","","",x["id"],why,
            x["words"][0],y["words"][0],x["words"][1],y["words"][1],""])
    assert bool(stats["panel"])==bool(lines),(name,stats)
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
