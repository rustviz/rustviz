"""Count the uses of unnamed places that get through to a caption."""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,sys,os,json,re

root=Path(sys.argv[1])
sources=json.loads((root/'sources.json').read_bytes())
def visit(value):
    if isinstance(value,dict):
        if 'text' in value and re.search(r'\bthe temporary on L[0-9]+',value['text'],re.I):
            yield value
        for v in value.values():yield from visit(v)
    elif isinstance(value,list):
        for v in value:yield from visit(v)

def one(key):
    page=json.loads(gzip.decompress((root/'pages'/(key+'.json.gz')).read_bytes()))
    c=page['checks']
    m=c['marks']
    bodies={b['body']:b for b in c['witnesses']}
    marks=defaultdict(dict)
    samples={}
    for mid,i in m['elements']:
        mark=m['list'][i]
        for s in page['claims'].get(mid,[]):
            for name in visit(s):
                b=mark['body']
                var=name.get('place',{}).get('local')
                temp=bodies.get(b,{}).get('temporaries',{}).get(str(var))
                if not temp:
                    kind='unresolved origin'
                else:
                    storage,row,reads,drops,single=temp
                    kind=('single use' if single else 'multiple uses' if reads>1 else 'use and destruction')+' '+storage
                subjects=next(iter(s['claim']))
                marks[kind][mid]=True
                samples.setdefault(kind,[key,mid,name,temp,subjects])
    return key,{k:len(m) for k,m in marks.items()},samples

if __name__=='__main__':
    counts=Counter();programs=Counter();shortest={};cases=set()
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for k,c,ex in pool.map(one,sorted(sources),chunksize=6):
            counts.update(c);programs.update(c.keys())
            if c:cases.add(k)
            for kind,v in ex.items():
                f=Path(sources[k])
                if 'tests/' not in f.as_posix():continue
                if kind not in shortest or f.stat().st_size<shortest[kind][0]:
                    shortest[kind]=(f.stat().st_size,v,f.read_text())
    totals={k:[n,programs[k]] for k,n in counts.items()}
    (root/'temporary.json').write_text(json.dumps(dict(counts=totals,files=len(cases),examples=shortest),
                                                   indent=2,ensure_ascii=False)+'\n')
    print(root.name,len(cases),'programs,',len(totals),'kinds of named temporary (marks/programs)',', '.join(f'{k} {n}/{p}' for k,(n,p) in totals.items()))
