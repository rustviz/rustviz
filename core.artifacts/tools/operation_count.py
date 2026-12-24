"""How many operations appeared in the marked copy, the compiler, and the inspected page?"""
import gzip,json,os,sys
from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
pages,run=map(Path,sys.argv[1:3])
def compare(row):
    key,census,_=row
    program=key+'.json.gz'
    raw=json.load(gzip.open(run/'original'/program))
    records=json.load(gzip.open(pages/'pages'/program))['checks']
    counts=Counter()
    for name in ('before','test mode only before'):counts[name]=census.get(name,0)
    base={b['name']:len(b['ops']['statements']) for b in raw['base']}
    names={b['body']:b['name']for b in records['rustc']}
    drawn={names[b['body']]:len(b['operations']) for b in records['witnesses']}
    counts['driver']=sum(len(b['ops']['statements'])for b in raw['base'])
    counts['rendered']=sum(len(b['operations'])for b in records['witnesses'])
    different={n:[base.get(n),drawn.get(n)]for n in set(base)|set(drawn)if base.get(n,0)!=drawn.get(n,0)}
    return counts,[key,counts,different] if counts['before']!=counts['rendered'] or counts['driver']!=counts['rendered'] else None

if __name__=="__main__":
    rows=list(map(json.loads,(run/'counts.jsonl').read_text().splitlines()))
    sums=Counter();miss=[]
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for c,r in pool.map(compare,rows,chunksize=10):
            sums.update(c)
            if r is not None:miss.append(r)
    (pages/'operation-count.json').write_text(json.dumps(dict(totals=sums,differences=miss),indent=2,sort_keys=True)+'\n')
    print(pages.name,len(rows),sums,len(miss),'programs with a difference')
