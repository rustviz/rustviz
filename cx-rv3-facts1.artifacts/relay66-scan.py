"""Triage a result displayed before an input of the very same call.
This uses the display proofs to select candidates only.
"""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import re

B=Path(os.environ['B'])
def inspect(job):
    tag,p=job
    raw=get(p)
    pairs=defaultdict(list)
    count=Counter(files=1)
    name=p.relative_to(B/tag)
    for x in raw['audit']['records']:
        if x['panel']=='timeline':
            pairs[x['mark']].append(x)
    alerts=[]
    for mark,items in pairs.items():
        if len(items)<2:continue
        for result in items:
            if result['fact']['kind']not in ('Relay','MacroInput','Result'):continue
            m=re.match(r'Edge\((bb\d+\[\d+\]), (bb\d+\[\d+\])\)',result["witness"])
            if not m:continue
            for x in items:
                q=x['fact']
                if x['body']!=result['body']:continue
                dest=q.get("to")or{}
                if not isinstance(dest,dict):continue
                called=dest.get("Call")
                if not called or called['at']!=m[1]:continue
                shape=result['fact']['kind'],q['kind']
                count['same site',shape]+=1
                if x['range'][0] < result['range'][0] and x['brief_range'][0]<result['brief_range'][0]:continue
                readings=[h for k,h in get(B/('hit-'+tag)/name)['list'] if h["id"]==mark]
                count['inverted',shape]+=1
                alerts.append(dict(file=str(name)[:-2],mark=mark,body=x['body'],who=called,before=result["id"],
                         after=x["id"],items=[dict(id=r["id"],fact=r["fact"]["kind"],at=r["witness"],
                         words=r["explain"],cue=r["cue"],arm=r["arm"])for r in items],targets=readings))
    return count,alerts
if __name__=="__main__":
    stats=Counter()
    with ProcessPoolExecutor(int(os.getenv('JOBS',3)))as pool:
        for counts,alerts in pool.map(inspect,[(tag,p)for tag in sys.argv[1:]for p in files(tag)],chunksize=6):
            stats.update(counts)
            for a in alerts:print(json.dumps(a,ensure_ascii=False))
    print(stats,file=sys.stderr)
