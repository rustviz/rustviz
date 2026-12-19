"""Triage only. Read CP63 joined reversals by proof shapes. Never used by the event reader."""
from read import *
from concurrent.futures import ProcessPoolExecutor
from collections import Counter,defaultdict
import re

base=Path(os.environ['RUNDIR'])/'big'
def sample(job):
    tag,file=job
    rel=file.relative_to(base/tag)
    data=get(file)
    stats=Counter()
    ids=defaultdict(list)
    groups=defaultdict(list)
    for r in data["audit"]["records"]:
        if r["panel"]=="timeline":
            ids[r["mark"]].append(r)
    pairs=defaultdict(list)
    for r in data["audit"]["records"]:
        q=r['fact']
        if q['kind'] in ('Borrow','Activate','Reserve','End') and q.get('loan'):
            loan=q['loan']
            key=(r["body"],loan['index'],loan['issue'],loan['region'])
            pairs[key].append(r)
    candidates=[]
    for k,xs in pairs.items():
        for x in xs:
            if x['fact']['kind']=="End":continue
            for y in xs:
                if (x['node']!=y['node'] and y['fact']['kind']=='End'
                        and x["fact"]["loan"]==y["fact"]["loan"]):
                    candidates.append((x,y))
    stats["programs"]+=1
    issues=[]
    if not candidates:return stats,issues
    hits=defaultdict(list)
    for j,m in get(base/("hit-"+tag)/rel)["list"]:
        if m.get("hit"):
            hits[m["id"]].append(m)
    for x,y in candidates:
        a,b=x['mark'],y['mark']
        if len(hits[a])!=1 or len(hits[b])!=1:continue
        words=hits[a][0]["words"]
        if words!=hits[b][0]["words"]:continue
        flags=[]
        for s,style in enumerate(("explain","brief")):
            i=x[style]
            e=y[style]
            if i and e and words[s].find(e)>=0 and words[s].rfind(i)>words[s].find(e):
                flags.append(s)
        shape=tuple(tuple(q["fact"]["kind"] for q in ids[k])for k in (a,b))
        if not flags:
            stats["ordered"]+=1
            stats["ok",shape]+=1
            continue
        stats["reversed"]+=1
        stats["reversed",shape]+=1
        facts=ids[a]+ids[b]
        same=all((p['body'],p['arm'],p['cue'])==(x['body'],x['arm'],x['cue'])for p in facts)
        point=x['witness'].startswith("Point(At(")and y['witness'].startswith("Edge(")
        stats["same arm",same,point]+=1
        stats["types",x['fact']['loan']['kind'],x['fact'].get('formatting')is not None]+=1
        issues.append(dict(file=str(rel)[:-2],marks=[a,b],shape=shape,flags=flags,same=same,point=point,
                     body=x["body"],loan=x["fact"]["loan"],witness=[p["witness"]for p in facts],words=words))
    return stats,issues

if __name__=='__main__':
    stats=Counter()
    with ProcessPoolExecutor(int(os.getenv("JOBS","2")))as p:
        for local,bad in p.map(sample,[(tag,f)for tag in sys.argv[1:]for f in files(tag)],chunksize=7):
            stats.update(local)
            for item in bad:print(json.dumps(item,ensure_ascii=False))
    for label,n in stats.most_common():print(n,label,file=sys.stderr)
