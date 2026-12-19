"""Trace the payload of the for-loop's next result to a named binding."""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import csv,multiprocessing
root=Path(os.environ["RUNDIR"])/"big"
def inspect(p):
    tag,file=p
    out=[];seen=0
    def text(v):
        return "bb%d[%d]"%tuple(v)
    for line in zlib.decompress(file.read_bytes()).splitlines():
        b=json.loads(line);g=b["blocks"]
        if not any(q.get("lang")=="IteratorNext"for q in g):continue
        def real(e):
            q=g[e["at"][0]]
            return q["real"] and not q["cleanup"]
        origins={};writes={}
        for i,e in enumerate(b["events"]):
            if not real(e):continue
            if e["k"]=="CallResult"and g[e['at'][0]].get("lang")=="IteratorNext"and "Desugaring(ForLoop)" in b['sites'][text(e["at"])]['lowering']:
                origins[e["place"]["local"]]=(i,e);seen+=1
            if e["k"]=="Assignment" and e["op"]=="Use" and not e["place"]["projection"]:writes[tuple(e["at"])]=i
        if not origins:continue
        records=get(file.with_suffix('.z'))["audit"]["records"]
        for i,e in enumerate(b["events"]):
            if not real(e)or e["k"] not in ("Copy","Move")or e["place"]["local"]not in origins:continue
            path=e["place"]["projection"]
            if path[:2]!=[{"downcast":1},{"field":0}]:continue
            w=writes.get(tuple(e["at"]));site=b["sites"][text(e['at'])]
            if w is None:continue
            l=b['events'][w]["place"]['local'];v=b['vars'][l]
            names=[q['name'] for q in v.get('names',[])if not q["place"]["projection"]]
            if len(names)!=1:continue
            name=names[0]
            key=text(e["at"])
            relevant=[r for r in records if r["body"]==b["body"]and key in r["witness"] and r["fact"]["kind"]in ("Store","Handoff","Move","Copy")]
            words=[x["explain"] for x in relevant]
            j,a=origins[e["place"]["local"]]
            kind="direct"if not path[2:] else "projection"
            tells=any("iterator"in s or "loop item" in s for s in words)
            result='item'if any("next item" in s or "iterator item"in s or 'iteration' in s for s in words)else 'other' if words else '-'
            out.append([str(file.relative_to(root/tag))[:-6],b['body'],i,w,site['line'],name,e['k'],e['place']['local'],text(a['at']),key,kind,result,v['ty'],' | '.join(words),str(path)])
    return seen,out
if __name__=='__main__':
    counts=Counter()
    w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    todo=[(tag,p)for tag in sys.argv[1:] for p in sorted((root/tag).rglob('*.rs.rustc'))]
    total=0
    with ProcessPoolExecutor(4,mp_context=multiprocessing.get_context('fork'))as pool:
        for seen,data in pool.map(inspect,todo,chunksize=8):
            total+=seen
            for r in data:w.writerow(r);counts[r[10],r[11],r[6]]+=1
    print(len(todo),'programs',total,'next calls',sum(counts.values()),'transfers',counts,file=sys.stderr)
