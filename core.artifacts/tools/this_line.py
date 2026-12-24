"""Count marks that use 'this line' as the borrower or raw recipient."""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys
root=Path(sys.argv[1])
sources=json.loads((root/'sources.json').read_bytes())

def one(key):
    d=json.loads(gzip.decompress((root/'pages'/(key+'.json.gz')).read_bytes()))
    rows=[]
    for mid,claims in d['claims'].items():
        found=set()
        for s in claims:
            c=s['claim']
            if isinstance(c,str):continue
            b=c.get('BorrowMade',{})
            if b.get('by')=='ThisLine':
                found.add(('reborrow' if b.get('reborrow') else 'borrow')+' '+b['how'])
            if c.get('RawPointer',{}).get('what',{}).get('text')=='this line':found.add('raw pointer')
        if found:rows.append([key,mid,sorted(found)])
    return rows

if __name__=='__main__':
    counts=Counter()
    programs=defaultdict(set)
    samples={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(root/'this-line.jsonl').open('w') as out:
        for rows in pool.map(one,sorted(sources),chunksize=6):
            for row in rows:
                key,mid,why=row
                for k in ['all']+why:
                    counts[k]+=1
                    programs[k].add(key)
                    prev=samples.get(k)
                    if not prev or Path(sources[key]).stat().st_size<Path(sources[prev[0]]).stat().st_size:samples[k]=row
                print(json.dumps(row),file=out)
    stats={k:[n,len(programs[k])] for k,n in counts.most_common()}
    (root/'this-line.json').write_text(json.dumps(dict(cases=stats,examples=samples),indent=2)+'\n')
    print(root.name,'This line, marks/programs',stats)
    if '--examples' in sys.argv:
        shown=set()
        for category,row in samples.items():
            key=row[0]
            if key in shown:continue
            p=Path(sources[key])
            print(category,p.name,row[1],'\n```rust\n'+p.read_text()+'\n```')
            shown.add(key)
