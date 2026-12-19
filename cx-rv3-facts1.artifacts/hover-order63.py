"""Diagnostic of joined captions only. Producer facts identify pairs of
interest. They are deliberately excluded from the independent ledgers."""
from collections import defaultdict,Counter
from concurrent.futures import ProcessPoolExecutor
from read import json,os,sys,Path,get,files
from re import escape,finditer

def sample(job):
    tag,f=job
    rel=f.relative_to(base/tag)
    d=get(f)
    pairs=defaultdict(list)
    ends=defaultdict(list)
    for r in d['audit']['records']:
        q=r['fact']
        if q['kind'] not in ('Borrow','Activate','Reserve','End') or not q.get('loan'):
            continue
        loan=q['loan']
        k=r['body'],r['panel'],loan.get('issue'),loan.get('region'),loan.get('index')
        (ends if q['kind']=='End' else pairs)[k].append(r)
    stats=Counter(figures=1)
    flags=[]
    if not ends or not pairs:
        return stats,flags
    hits=defaultdict(list)
    for _,t in get(base/("hit-"+tag)/rel)["list"]:
        if t.get("hit"):
            hits[t["id"]].append(t)
    for k in sorted(set(ends).intersection(pairs),key=repr):
        for issue in pairs[k]:
            for end in ends[k]:
                if end['fact']['loan']!=issue['fact']['loan'] or issue['node']==end['node']:
                    continue
                a,b=issue['mark'],end['mark']
                if len(hits[a])!=1 or len(hits[b])!=1:
                    stats['nonunique or unreachable']+=1
                    continue
                if hits[a][0]['words']!=hits[b][0]['words']:
                    continue
                stats['joined pairs']+=1
                bad=[]
                words=hits[a][0]['words']
                for n,style in enumerate(('explain','brief')):
                    first,second=issue[style],end[style]
                    if not first or not second:
                        continue
                    x=[v.start()for v in finditer(escape(first),words[n])]
                    y=[v.start()for v in finditer(escape(second),words[n])]
                    if not x or not y:
                        stats['absent '+style]+=1
                    elif max(x)>min(y):
                        bad.append(dict(style=style,begin=first,end=second,spots=[x,y]))
                    else:
                        stats['ordered '+style]+=1
                if not bad:
                    continue
                stats['candidate pairs']+=1
                stats[issue['fact']['kind']]+=1
                flags.append(dict(tag=tag,program=str(rel)[:-2],body=issue['body'],loan=issue['fact']['loan'],
                                 operation=issue['fact']['kind'],issue=issue['witness'],end=end['witness'],
                                 marks=[a,b],at=hits[b][0]["hit"],words=words,bad=bad))
    if flags:
        stats['affected']+=1
    return stats,flags

base=Path(os.environ["RUNDIR"])/"big"
if __name__=="__main__":
    stats=Counter()
    jobs=[(t,f)for t in sys.argv[1:]for f in files(t)]
    with ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        for counts,flags in pool.map(sample,jobs,chunksize=6):
            stats.update(counts)
            for x in flags:print(json.dumps(x,ensure_ascii=False))
    print(stats,file=sys.stderr)
