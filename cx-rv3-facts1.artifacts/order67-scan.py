"""Triage question operands and temporary reborrows by their proof records.
Check the suspected inversions with the independent raw MIR and browser.
"""
from read import *
from collections import defaultdict,Counter
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ["B"])

def inspect(pair):
    tag,p=pair
    raw=get(p)
    name=str(p.relative_to(B/tag))[:-2]
    nodes=defaultdict(list)
    for q in raw["audit"]["records"]:
        if q["panel"]=="timeline":nodes[q["mark"],q["body"]].append(q)
    rows=[]
    counters=Counter(files=1)
    hits=None
    for (mark,owner),seq in nodes.items():
        for pos,q in enumerate(seq):
            f=q["fact"]
            if f["kind"]=="Handoff" and (d:=f["delivery"])["destination"] and isinstance(d["destination"],dict) and d["destination"].get("Argument",{}).get("callee")=="the ? operator":
                cat="question"
                cases=[(i,x["fact"]["via"]["EarlyReturn"])for i,x in enumerate(seq)
                       if x["fact"]["kind"]=="Result"and isinstance(x["fact"]["via"],dict)and "EarlyReturn"in x["fact"]["via"]]
                identity=[i for i,y in cases if y["branch"]==d["read"]and y["input"]==d["input"]]
                before=[i for i,x in enumerate(seq)if x["witness"] in ["Point(At("+v+"))"for v in d["definitions"]]]
                shape=(tuple(d["origin"])if isinstance(d["origin"],dict)else d["origin"],len(cases),len(identity),bool(any(i<pos for i in identity)))
            elif f["kind"]=="Relay" and isinstance(f["mode"],dict) and f["mode"].get("Lent",{}).get("deref"):
                cat="temporary"
                identity=[i for i,x in enumerate(seq) if x["fact"]["kind"]=="Drop"and x["fact"]["temporary"]]
                if not identity:continue
                before=[]
                shape=(f["receiver"],f["argument"],tuple(identity))
            else:continue
            counters[cat,shape]+=1
            if hits is None:hits=get(B/("hit-"+tag)/p.relative_to(B/tag))["list"]
            rows.append(dict(file=name,body=owner,mark=mark,category=cat,at=pos,shape=shape,defs=before,after=identity,
                   records=[{k:r[k]for k in ("id","witness","fact","explain","brief","cue","arm")}for r in seq],
                   hits=[(a,t)for a,t in hits if t['id']==mark]))
    return counters,rows
if __name__=="__main__":
    stats=Counter()
    with ProcessPoolExecutor(int(os.getenv('JOBS',4)))as pool:
        for n,seq in pool.map(inspect,[(tag,p)for tag in sys.argv[1:]for p in files(tag)],chunksize=6):
            stats.update(n)
            for x in seq:print(json.dumps(x,ensure_ascii=False))
    print(stats,file=sys.stderr)
