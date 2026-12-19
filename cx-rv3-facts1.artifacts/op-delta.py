"""Account for panel and pointer changes separately."""
from read import *
from collections import Counter
import re,hashlib,csv,multiprocessing
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['RUNDIR'])/'big'
left,right=sys.argv[1:3]

def explain(q,r):
    if r.get('addition') or r.get('addition_input'):return "operator and its return edge"
    if r['phrase']=="MethodResult":return "receiver on preceding borrow"
    if "then reborrow" in r["brief"]:return "fresh borrow and reborrow"
    if "last direct use of " in r['explain'] and "for this borrow" in r['brief']:return "last direct use for borrow"
    if '+' in r['explain'] and 'add' in q['explain']:return "operator on related mark"
    return "check:"+q["fact"]["kind"]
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
        order=all(Counter(X.split())==Counter(Y.split()) for X,Y in zip(x['words'],y['words']))
        why="same words in issue order" if order else "participant wording or order"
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
