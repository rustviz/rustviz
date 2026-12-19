"""Triage. Report raw mark and clause combinations needing order checks."""
from read import *
from concurrent.futures import ProcessPoolExecutor
from collections import Counter,defaultdict
base=Path(os.environ["RUNDIR"])/"big"
def group(job):
    file,rows=job
    tag,=[pre+sys.argv[2] for pre in ["","generated-","examples-"] if (base/(pre+sys.argv[2])/(file+".z")).exists()]
    data=get(base/tag/(file+".z"))
    elts=defaultdict(list)
    for m in ET.fromstring(data["timeline_panel"]).iter():
        elts[m.get('data-rv-id')].append(m)
    stats=Counter()
    samples={}
    for row in rows:
        x,y=row["marks"]
        if len(elts[x])!=1 or len(elts[y])!=1:
            stats["repeated label"]+=1;continue
        a,b=elts[x][0],elts[y][0]
        index=row['loan']['index']
        def tk(k,n):return n.get('data-rv-'+k,"").split()
        sites=tk("from-site",a)
        cross=sites and set(sites)<=set(tk("site",b))
        issue=row['loan']['issue']
        exact='Borrow@'+issue+'/loan'+str(index)
        hit=exact in tk("effect",a) and exact in tk("effect",b)
        stop=any(s.startswith('BorrowEnd@')and s.endswith('/loan'+str(index))for s in tk("effect",b))
        has=index is not None
        glyph=a.get("data-rv-kind")
        dot=b.get("data-rv-kind")
        pairs=[(a.get("data-tooltip-"+k),b.get("data-tooltip-"+k))for k in ("text","brief")]
        straight=all(w==t+" "+s for w,(s,t)in zip(row["words"],pairs))
        body=(row["same"],row["point"])
        facts=row["shape"]
        line=(a.get('data-rv-line')==b.get('data-rv-line'))
        stats["kind",glyph,dot]+=1
        stats["site",bool(cross),has,hit,stop]+=1
        stats["straight", straight, line,body]+=1
        stats["has",has,tuple(row["flags"])]+=1
        stats["column",a.get("data-hash")==b.get("data-hash"),a.get("data-rv-var")==b.get("data-rv-var")]+=1
        stats["ex",tuple(facts[0]),tuple(facts[1])]+=1
        key=(str(facts),body,straight,has)
        samples.setdefault(key,(file,row['marks'],pairs[0],row['witness'],row["words"][0],a.get("data-rv-effect"),b.get("data-rv-effect")))
    return stats,samples
if __name__=="__main__":
    files=defaultdict(list)
    for line in open(base/(sys.argv[1]+".jsonl")):
        s=json.loads(line)
        files[s["file"]].append(s)
    stats=Counter()
    samples={}
    with ProcessPoolExecutor(4) as p:
        for count,ss in p.map(group,files.items(),chunksize=10):
            stats.update(count)
            for k,v in ss.items():samples.setdefault(k,v)
    print("files",len(files),file=sys.stderr)
    for k,v in stats.most_common():print(v,k,file=sys.stderr)
    for k,s in samples.items():
        print(json.dumps([k,*s],ensure_ascii=False))
