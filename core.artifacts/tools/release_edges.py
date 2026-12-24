"""A borrow ends on an edge. Compare the edge behind each drawn mark
against the dataflow and an independent dump of rustc's BorrowSet.
The edge state is decisive at joins. Incoming loans on unrelated edges
of the destination cannot keep the loan alive on the edge under test.
"""
import collections,gzip,json,os,sys
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
from collections import Counter,defaultdict
root=Path(sys.argv[1])

def index(data):
    return {(b['body'],e['loan'],tuple(e['at']),tuple(e['successor']))
            for b in data['rustc'] for e in b['events'] if e['k']=='LoanEnd' and not e['imaginary']}

def one(key):
    d=json.loads(gzip.decompress((root/'pages'/(key+'.json.gz')).read_bytes()))
    c=d['checks']
    m=c['marks']
    tables={b['body']:b for b in c['witnesses']}
    status=Counter()
    examples={}
    discrepancies=[]
    recorded=index(c)
    for mid,j in m['elements']:
        mark=m['list'][j]
        said=[x['claim']['BorrowEnds'] for x in d['claims'].get(mid,[]) if isinstance(x['claim'],dict)
              and 'BorrowEnds' in x['claim']]
        truth=[]
        mark_belongs=set()
        def record(k,n,r,why=None):
            memo=[key,mid,k,n,r,why]
            if k.startswith('error'):discrepancies.append(memo)
            status[k]+=1
            examples.setdefault(k,memo)
        for b,part in mark['reason']['parts']:
            for q in part['causes']:
                f=q['fact']
                if not isinstance(f,dict) or 'End' not in f:continue
                body=tables[b]
                loc=body['locations']
                a=body['releases'][f['End']]
                n=a['loan']
                mark_belongs.add((b,n))
                x,y=a['from'],a['to']
                u=tuple(loc[x])
                v=tuple(loc[y]) if y is not None else None
                if not a['before']:record('error inactive before',n,q['row'],a)
                if a['after']:record('error live after',n,q['row'],a)
                if q['way'] is None:
                    if a['surviving'] or q['at']!=x:record('error wrong point',n,q['row'],a)
                elif q['way']!=a['edge'] or q['at']!=y:record('error wrong edge',n,q['row'],a)
                if v is None:record('exit',n,q['row'],a)
                elif (b,n,u,v) in recorded:record('compiler end',n,q['row'],[u,v])
                elif a['joined']:record('edge into live join',n,q['row'],[u,v])
                else:record('error missing compiler end',n,q['row'],[u,v])
                truth.append(n)
        told={n for x in said for n in x.get('loans',[])}
        for n in told.difference(truth):record('error end without release',n,None)
        if truth and not said:record('error release without end',truth,None)
        if truth:
            status['end occurrences']+=len(truth)
            status['marks']+=1
        if said and mark['kind']=='Arrow':
            if ':arrow:' not in mid:record('shortened arrow ID',truth,None)
            status['back arrows']+=1
            if all(not s['last'] for s in said):record('reasonless',truth,None)
    return key,status,discrepancies,examples

if __name__=='__main__':
    keys=sorted(json.loads((root/'sources.json').read_bytes()))
    counts=Counter()
    programs=Counter()
    samples={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool, (root/'edges.jsonl').open('w') as log:
        for path,status,bad,examples in pool.map(one,keys,chunksize=7):
            counts.update(status)
            programs.update(status.keys())
            for e in bad:print(json.dumps(e,ensure_ascii=False,separators=(',',':')),file=log)
            for k,v in examples.items():samples.setdefault(k,v)
    total={k:[n,programs[k]] for k,n in sorted(counts.items())}
    (root/'edges.json').write_text(json.dumps(dict(counts=total,examples=samples),indent=2,ensure_ascii=False)+'\n')
    print(root.name,'end witnesses on',len(keys),'files,',sum(k.startswith('error') for k in total),'error groups. Cases/programs',', '.join(f'{k} {n}/{p}' for k,(n,p) in total.items()))
