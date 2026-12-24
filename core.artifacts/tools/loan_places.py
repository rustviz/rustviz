"""Check issued loans on the actual SVGs against rustc's BorrowSet, by body and index.

This is a second property independent of the blind checker. It never changes
the facts sent to the judge. No loan index is invented for untracked borrows.
"""
from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import gzip,json,os,sys

folder=Path(sys.argv[1])
def named(value):
    if isinstance(value,dict):
        if 'loan' in value and 'what' in value and 'how' in value:
            yield value['loan'],value['what'],value['how']
        for v in value.values(): yield from named(v)
    if isinstance(value,list):
        for v in value:yield from named(v)

def subjects(tag,c):
    if not isinstance(c,dict):return
    if 'loan' in c:
        yield c['loan'],[c['what']],c.get('how')
    if 'loans' in c:
        names=c.get('of',c.get('borrows',[]))
        for i,n in enumerate(c['loans']):
            yield n,[names[i]] if len(names)==len(c['loans']) else names,c.get('how')

def mismatch(place,how,names,mode):
    if not any(p.get('place')==place for p in names):
        ps=[n.get('place',{}) for n in names]
        for p in ps:
            if p.get('local')!=place['local']:continue
            q=p.get('projection',[])
            want=place['projection']
            if want[:len(q)]==q: return 'shorter projection'
            if q[:len(want)]==want:return 'longer projection'
            return 'sibling projection'
        return 'different local'
    if mode and mode!=how:return 'other kind'
    return 'same'

def one(key):
    d=json.loads(gzip.decompress((folder/'pages'/(key+'.json.gz')).read_bytes()))
    checks=d['checks']
    marks=checks['marks']
    table={(b['body'],l['loan']):(l['place'],'Shared' if l['kind']=='Shared' else 'Mutable')
           for b in checks['rustc'] for l in b['loans']}
    counts=Counter()
    examples={}
    problems=[]
    def tally(k,example):
        counts[k]+=1
        examples.setdefault(k,example)
    for mid,i in marks['elements']:
        mark=marks['list'][i]
        ids=set()
        for body,proof in mark['reason'].get('parts',[]):
            for cause in proof.get('causes',[]):
                for n,what,how in named(cause['data']):
                    ids.add((body,n))
                    if (body,n) not in table:
                        verdict='missing loan'
                    else:
                        p,h=table[body,n]
                        verdict=mismatch(p,h,[what],how)
                    tally('fact '+verdict,[mid,body,n,what])
        for claim in d['claims'].get(mid,[]):
            if not isinstance(claim['claim'],dict):continue
            (tag,c),=claim['claim'].items()
            if tag in ('BorrowMade','Borrowed','Reserved','BorrowEnds','IsBorrowing','UntilDrop'):
                tally('mentions '+tag,[mid])
                if 'loan' not in c and not c.get('loans'):tally('untracked '+tag,[mid])
            for n,places,how in subjects(tag,c):
                bodies={b for b,q in ids if q==n} or {mark['body']}
                loans=[table[b,n] for b in bodies if (b,n) in table]
                verdicts=[mismatch(p,h,places,how) for p,h in loans]
                if not verdicts:verdict='missing loan'
                elif len(set(verdicts))>1:verdict='ambiguous body'
                else:verdict=verdicts[0]
                example=[mid,list(bodies),n,places,loans]
                tally('claim '+tag+' '+verdict,example)
                if verdict!='same':problems.append([key,tag,verdict,*example])
                for place in places:
                    if 'temporary' in place.get('text','') or 't₍' in place.get('text',''):
                        tally('spelling temporary '+tag,example)
                    if any(isinstance(x,dict) and not set(x).issubset({'field'}) for x in place.get('place',{}).get('projection',[])):
                        tally('spelling complex '+tag,example)
    return key,counts,examples,problems

if __name__=='__main__':
    all_keys=sorted(json.loads((folder/'sources.json').read_bytes()))
    counts=Counter()
    files=Counter()
    examples={}
    num=bad=0
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(folder/'origins.jsonl').open('w') as log:
        for key,cases,samples,problems in pool.map(one,all_keys,chunksize=8):
            counts.update(cases)
            files.update(cases.keys())
            for k,ex in samples.items(): examples.setdefault(k,[key,*ex])
            num+=len(problems)
            bad+=bool(problems)
            for p in problems:print(json.dumps(p,ensure_ascii=False,separators=(',',':')),file=log)
    data={k:[v,files[k]] for k,v in sorted(counts.items())}
    (folder/'origins.json').write_text(json.dumps(dict(cases=data,examples=examples),indent=2,ensure_ascii=False)+'\n')
    groups={k:v for k,v in data.items() if k.startswith(('claim ','fact ')) and not k.endswith(' same')}
    print(folder.name,'borrow places on',len(all_keys),'programs',num,'claim conflicts in',bad,'programs',len(groups),'groups (cases/programs)',', '.join(f'{t} {x}/{y}' for t,(x,y) in groups.items()))
