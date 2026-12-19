"""Diagnostic: collect every partial-move stroke, including the moves
of the same MIR base. Do not use these observations to grant credit."""
from read import *
import csv,multiprocessing
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['RUNDIR'])/'big'
def check(pair):
    tag,f=pair
    name=str(f.relative_to(B/tag))[:-2]
    stats=Counter(figures=1)
    found=[]
    data=get(f)
    claims=[x for x in data["audit"]["records"] if x["fact"]["kind"]=="Access" and
            isinstance(x["fact"]["access"],dict) and set(x["fact"]["access"])&{"PartMoved","Partial","Refilled"}]
    if not claims:return stats,[]
    bodies={r["body"]:r for r in map(json.loads,zlib.decompress(f.with_suffix('.rustc').read_bytes()).splitlines())}
    for x in claims:
        k=next(iter(x["fact"]["access"]))
        p=x["fact"]["place"]["id"]
        l=p["local"]
        q=x["body"];b=bodies[q]
        moves=[e for e in b["events"]if e["k"]=="Move"and e["place"]["local"]==l and e["move_out"] and not e["copy_type"]]
        projs=[e["place"]["projection"]for e in moves]
        def kind(s):
            return s if isinstance(s,str)else next(iter(s))
        types=sorted({kind(step) for path in projs for step in path})
        why=','.join(types)or'none'
        state=k if "may have"not in x["explain"] else "may"
        stats[state]+=1;stats[(state,why)]+=1
        pts=["bb%d[%d]"%tuple(e["at"])+':'+str(e['place']['projection'])for e in moves]
        found.append([tag,name,q,x["id"],x["mark"],x["role"],state,why,b["vars"][l].get("ty"),x["explain"],x["brief"],x["witness"],';'.join(pts)])
    return stats,found

tag=sys.argv[1]
s=Counter()
w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
sets=[tag,"examples-"+tag,"generated-"+tag]
with ProcessPoolExecutor(int(os.environ.get("JOBS",3)),mp_context=multiprocessing.get_context("fork"))as pool:
    for t,rows in pool.map(check,[(v,f)for v in sets for f in files(v)],chunksize=4):
        s.update(t);w.writerows(rows)
print(s,file=sys.stderr)
