"""Index candidate or-pattern deliveries and colocated proof records.
The selection doesn't establish that different assignments on one mark
are alternatives. Inspect MIR occurrences and binding spans separately.
"""
from read import *
from collections import defaultdict,Counter
from concurrent.futures import ProcessPoolExecutor
import re
B=Path(os.environ['B'])

def check(job):
    tag,p=job
    raw=get(p)["audit"]
    name=str(p.relative_to(B/tag))[:-2]
    rows=defaultdict(list)
    for q in raw["records"]:
        if q["panel"]=="timeline":rows[q["body"]].append(q)
    candidates=[]
    for owner,family in rows.items():
        targets={d["or_pattern"]for q in family if(d:=q['fact'].get('delivery'))and d.get('or_pattern')}
        if not targets:continue
        marks=set()
        selected={}
        for q in family:
            at=re.search(r'bb\d+\[\d+\]',q['witness'])
            hit=at[0] if at and at[0]in targets else None
            dest=[a for a in q['route']if a in targets]
            if hit or dest:
                selected[q["id"]]=(hit,dest)
                marks.add(q["mark"])
        for q in family:
            if q["mark"]in marks:
                candidates.append(dict(file=name,body=owner,key=q["id"],selected=selected.get(q["id"]),
                    mark=q['mark'],fact=q["fact"],at=q["witness"],arm=q["arm"],cue=q["cue"],route=q['route'],
                    words=[q["explain"],q["brief"]],label=q["label"]))
    return candidates

if __name__=="__main__":
    stats=Counter()
    with ProcessPoolExecutor(int(os.getenv("JOBS",3)))as pool:
        for outcome in pool.map(check,[(tag,p)for tag in sys.argv[1:]for p in files(tag)],chunksize=8):
            stats["files"]+=1
            if outcome:stats["candidates"]+=1
            for x in outcome:
                if x["selected"]:stats[x["fact"]["kind"]]+=1
                print(json.dumps(x,ensure_ascii=False))
    print(stats,file=sys.stderr)
