"""Diagnostic only. Pairs of loan and end proofs sharing a physical tooltip."""
from read import files,get,Path,json,collections,os,sys
from concurrent.futures import ProcessPoolExecutor
def read_mark(job):
    key,f=job
    d=get(f)
    seen=collections.defaultdict(list)
    results=[]
    count=0
    for row in d['audit']['records']:
        kind=row['fact']['kind']
        if kind not in ('Borrow','End','Reserve','Activate'):continue
        loan=row['fact']['loan']
        uid=(row['body'],row['panel'],row['node'],loan['index'],loan['issue'])
        if kind=='End':
            seen[uid].append(row)
            continue
        count+=1
        for before in seen.get(uid,()):
            if before['fact']['loan']==loan:
                results.append(dict(program=str(f.relative_to(Path(os.environ['RUNDIR'])/'big'/key))[:-2],v=key,
                    uid=uid,kind=kind,mark=row['mark'],a=before['explain'],b=row['explain'],
                    begin=row['witness'],end=before['witness'],usage=row['fact'].get('usage'),
                    armb=before['arm'],arma=row['arm'],order=[before['range'],row['range']]))
    return count,results

if __name__=='__main__':
    todo=[(key,f) for key in sys.argv[1:] for f in files(key)]
    totals=collections.Counter(files=len(todo))
    with ProcessPoolExecutor(int(os.getenv('JOBS',3))) as p:
        for n,rows in p.map(read_mark,todo,chunksize=4):
            totals['printed issues']+=n
            totals['reversed pairs']+=len(rows)
            if rows:totals['affected']+=1
            for x in rows:print(json.dumps(x,ensure_ascii=False))
    print(totals,file=sys.stderr)
