"""Losses / gains by primitive identity for human review. No event coverage claims."""
from read import *
from collections import Counter,defaultdict
import re,multiprocessing
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['RUNDIR'])/'big'
def check(job):
    old,new,name=job
    pair=[get(B/d/name)['audit'] for d in (old,new)]
    def key(q):
        f=q['fact']
        if f['kind']=='Caption':
            tag=next(iter(f['label']))
            kind='Caption/'+tag
        else: kind=f['kind']
        return (q['body'],kind,q['witness'])
    allr=[a['records'] for a in pair]
    cnt=[Counter(map(key,rows)) for rows in allr]
    out=[]
    for i,(x,y) in enumerate(((0,1),(1,0))):
        c=cnt[x]-cnt[y]
        if not c:continue
        overs={p.get('evidence','') for p in pair[y]['gaps'] if p['reason']=='word limit'}
        kept=Counter((key(q),q['mark']) for q in allr[y])
        for q in allr[x]:
            k=key(q)
            if not c[k]:continue
            if kept[k,q['mark']]>0:
                kept[k,q['mark']]-=1
                continue
            c[k]-=1
            reason='limit' if any(str(q['body'])+':'+q['witness']+':' in x for x in overs) else ''
            out.append([str(name)[:-2],'-+'[i],reason,*k,q['mark'],q['explain'],q['brief']])
    return out

if __name__=='__main__':
    tag,*argv=sys.argv[1:]
    jobs=[]
    for old,new in zip(argv[::2],argv[1::2]):
        jobs.extend((old,new,f.relative_to(B/old)) for f in files(old))
    c=Counter()
    with ProcessPoolExecutor(int(os.getenv("JOBS",4)),mp_context=multiprocessing.get_context("fork")) as pool,(B/(tag+'.jsonl')).open('w') as out:
        for losses in pool.map(check,jobs,chunksize=6):
            for x in losses:
                c[(x[1],x[2],x[4])]+=1
                print(json.dumps(x,ensure_ascii=False),file=out)
    print(c)
