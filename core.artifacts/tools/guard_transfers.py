"""Test guard loans using the compiler binding form and gap edges.

Require the other half too. The operations through the pointer keep
their claims and all visible guard lifetimes have an actual recipient.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import os,json,gzip,sys

old,new=map(Path,sys.argv[1:3])
files=json.load(open(new/'sources.json'))
original=json.load(gzip.open(Path(__file__).resolve().parents[1]/'written/after/increases.json.gz'))
regressions=defaultdict(list)
for v in original:
    proof=v['proof']
    if proof.get('guard'):
        regressions[v['file']].append((v['mark'],proof['store']))


def load(root,k):
    return json.load(gzip.open(root/'pages'/(k+'.json.gz')))


def ptrs(x):
    if isinstance(x,dict):
        if 'local' in x and 'projection'in x:yield x
        for v in x.values():yield from ptrs(v)
    if isinstance(x,list):
        for v in x:yield from ptrs(v)


def index(q,by_body):
    made=defaultdict(list)
    used=Counter()
    columns=set()
    marks=q['checks']['marks']
    for mid,j in marks['elements']:
        m=marks['list'][j]
        b=m['body']
        if b not in by_body:continue
        if m['kind']=='Header':
            for p in m['on']['Column']['places']:
                if not p['projection']:columns.add((b,p['local']))
        for c in q['claims'][mid]:
            claim=c['claim']
            if not isinstance(claim,dict):continue
            if 'BorrowMade' in claim:
                r=claim['BorrowMade']
                if r.get('loan') is not None:made[b,r['loan']].append([mid,'begin',r])
            if 'BorrowEnds' in claim:
                r=claim['BorrowEnds']
                for loan in r['loans']:made[b,loan].append([mid,'end',r])
            # A real use has at least the implicit first dereference.
            for p in ptrs(claim):
                if p['local'] in by_body[b] and p['projection'][:1]==['deref']:
                    used[b,p['local'],json.dumps(c,sort_keys=True)]+=1
    return made,used,columns


def recognized(shown,has_column,crosses):
    if not crosses:return not shown and not has_column
    return has_column and any(t=='begin' and 'Holder' in x['by'] for _,t,x in shown)


def one(k):
    q=load(new,k)
    d=q['checks']
    guards={v['body']:{i for i,x in enumerate(v['vars'])if x['guard_ref']}for v in d['rustc']}
    guards={b:s for b,s in guards.items() if s}
    if not guards:return k,{},[],[]
    prev,uses0,c0=index(load(old,k),guards)
    curr,uses,c1=index(q,guards)
    stats=Counter()
    proofs=[]
    problems=[]
    if uses!=uses0:problems.append(('dereferenced claims',list((uses0-uses).items()),list((uses-uses0).items())))
    stats['unchanged uses through the pointer']=(uses0&uses).total()
    targets=set()
    for w in d['witnesses']:
        b=w['body']
        if b not in guards:continue
        v=next(bod for bod in d['rustc'] if bod['body']==b)
        ways=set(e for c in w['cuts']for e in c[3])
        for r in v['loans']:
            i=r['loan']
            p=r['store']
            l=p['local']
            if p['projection'] or l not in guards[b]:continue
            if not any(n==r['at'] for n in w['locations']):continue
            assert v['vars'][l]['ref']
            seen=[e for e in sorted(ways) if i in w['active'][e]]
            before,now=prev[b,i],curr[b,i]
            header=(b,l)in c1
            if not recognized(now,header,seen):problems.append(('wrong visibility',b,r,seen,now,header))
            elif recognized(now,header,not seen):problems.append(('missed bad visibility',b,i))
            else:stats['reversed visibility detected']+=1
            if seen:
                stats['survives a gap']+=1
                if now!=before or (b,l)not in c0:problems.append(('lost holder',b,i,now,before))
            else:
                stats['internal']+=1
                targets.add((tuple(r['at']),l))
                for _,t,claim in before:
                    key='end' if t=='end' else claim['by']
                    stats['removed '+(next(iter(key)) if type(key)==dict else key)]+=1
            proofs.append([b,i,r,seen,before,now])
    for mid,e in regressions[k]:
        target=e['store']['local']
        if (tuple(e['at']),target) not in targets:
            problems.append(('former regression',mid,e))
        else:stats['former regression']+=1
    return k,stats,proofs,problems


if __name__=='__main__':
    counts=Counter()
    prog=Counter()
    proof={}
    bad={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS']))as pool:
        for k,st,ps,issues in pool.map(one,sorted(files),chunksize=10):
            counts.update(st)
            prog.update(z for z,n in st.items() if n)
            if ps:proof[k]=ps
            if issues:bad[k]=issues
    summary={'counts':{s:[n,prog[s]]for s,n in counts.items()},'failures':bad}
    print(new.name,'guard transfers',summary['counts'],'problems',len(bad))
    (new/'guard-transfers.json').write_text(json.dumps(summary,indent=2)+'\n')
    (new/'guard-transfers.json.gz').write_bytes(gzip.compress(json.dumps(proof,ensure_ascii=False).encode(),mtime=0))
    assert not bad and counts['former regression']==sum(map(len,regressions.values()))
