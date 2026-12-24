"""Forward direction. Did a real rustc probe fit in each piece carrying a limit?
Group by body and row, regardless of which variable the probe asked about.
"""
import json,os,sys,gzip
from collections import Counter
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor

source,markers,answers=map(Path,sys.argv[1:4])

def inspect(item):
    key=item['program']
    path=source/'tables'/(key+'.json')
    refs=markers/'states'/(key+'.json')
    if not path.is_file():return Counter({'file missing':1}),[]
    hits={int(row):fn for row,fn,*_ in json.loads(refs.read_bytes())} if refs.is_file() else {}
    counts=Counter()
    failed=[]
    for body in json.loads(path.read_bytes())['bodies']:
        fn=body['name']
        for a,b,slot,name,_,n,e,flags,sentence,_ in body['positions']:
            c=sentence['claim'] if sentence else {}
            if not any(w in c for w in ('Borrowed','Reserved','Guard')):continue
            counts['shown']+=1
            rows=range(a+1,b+1)
            ok=[r for r in rows if str(r) in item.get('lines',{})]
            if 'lines' not in item:kind='file not asked'
            elif not ok:kind='no accepted insertion'
            elif any(hits.get(r)==fn for r in ok):kind='same body'
            elif any(r not in hits for r in ok):kind='not located'
            else:kind='other body'
            counts[kind]+=1
            if kind!='same body':
                failed.append((kind,key,fn,name,a,b,n,e,c,[hits.get(r) for r in ok]))
    return counts,failed

if __name__=='__main__':
    counts=Counter();programs=Counter();examples={}
    with (source/'limits-at-gaps.jsonl').open('w') as f,gzip.open(answers,'rt') as rows,ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for c,bad in pool.map(inspect,map(json.loads,rows),chunksize=6):
            counts.update(c);programs.update(c.keys())
            for row in bad:
                examples.setdefault(row[0],row)
                print(json.dumps(row,ensure_ascii=False),file=f)
    stats={k:[v,programs[k]] for k,v in counts.items()}
    (source/'limits-at-gaps.json').write_text(json.dumps(dict(cases=stats,examples=examples),indent=2)+'\n')
    print(source.name,'limits at insertion probes pieces/programs',', '.join(f'{k} {n}/{p}'for k,(n,p)in stats.items()))
