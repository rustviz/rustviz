"""Which reference is delivered after coercion?

Find double indirections in the compiler dump. Match hidden t=&r and
the loan of **t to the old and new statements on the actual page.
A reference to the reference itself has no second indirection.
"""
from collections import defaultdict,Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,os,sys,json
sys.path.insert(0,str(Path(__file__).resolve().parent))
from written_names import dereference

before,after=map(Path,sys.argv[1:3])
paths=json.load(open(after/'sources.json'))


def load(base,key):
    return json.load(gzip.open(base/'pages'/(key+'.json.gz')))


def index(q):
    marks=q['checks']['marks']
    labels={}
    loans=defaultdict(list)
    ends=defaultdict(list)
    for mid,i in marks['elements']:
        m=marks['list'][i]
        b=m['body']
        if m['kind']=='Header':
            col=m['on']['Column']
            for p in col['places']:
                if not p['projection']:labels[b,p['local']]=col['label']
        for c in q['claims'][mid]:
            r=c['claim']
            if not isinstance(r,dict):continue
            if 'BorrowMade' in r:
                r=r['BorrowMade']
                p=r['what']['place']
                loans[b,p['local']].append((mid,r))
            if 'BorrowEnds' in r:
                r=r['BorrowEnds']
                for n in r['loans']:ends[b,n].append((mid,r))
    return labels,loans,ends


def check(v,src,headers,first,last,c):
    p=c['what']
    proof=dereference(v,src,p['place'],p.get('var'),p['text'],headers)
    return proof==(first,last) and c.get('reborrow') is True and c.get('loan')==last.get('loan') and \
        c['how']==('Shared' if last['kind']=='Shared' else 'Mutable')


def one(k):
    q=load(after,k)
    d=q['checks']
    records=[]
    bad=[]
    stats=Counter()
    source=Path(paths[k]).read_bytes()
    prior=None
    for v in d['rustc']:
        b=v['body']
        cases=[e for e in v['events']if e['k']in ('Borrow','Reservation') and
            e['place']['projection']==['deref','deref']]
        if not cases:continue
        w=next((x for x in d['witnesses']if x['body']==b),None)
        if w is None:continue
        edges=set(e for c in w['cuts'] for e in c[3])
        for last in cases:
            if last['at'] not in w['locations']:continue
            t=last['place']['local']
            tmp=v['vars'][t]
            if tmp['user'] or tmp['arg'] or tmp['guard_ref']:continue
            origin=[l for l in v['loans'] if l['store']==dict(local=t,projection=[])]
            if not origin:continue
            if len(origin)!=1:
                bad.append(('ambiguous',b,last,origin))
                continue
            first=origin[0]
            p=first['place']
            r=p['local']
            var=v['vars'][r]
            if not var['ref'] or p['projection'] or not var.get('names'):
                stats['other double projection']+=1
                continue
            if prior is None:
                prior=index(load(before,k))
                now=index(q)
            headers,made,ends=now
            i=first['loan']
            old=[a for a in prior[1][b,r] if a[1].get('loan')==i]
            new=[a for a in made[b,t] if a[1]['what']['place']==last['place']]
            wrong=[a for a in made[b,r] if a[1].get('loan')==i]
            active=[e for e in sorted(edges) if i in w['active'][e]]
            same=lambda a:Counter(json.dumps(c['by'],sort_keys=True)for _,c in a)
            if wrong or not old or same(old)!=same(new):
                bad.append(('recipients',b,first,last,wrong,old,new))
            if bool(ends[b,i])!=bool(active and prior[2][b,i]):
                bad.append(('end',b,i,active,ends[b,i],prior[2][b,i]))
            for m,c in new:
                right=lambda x:check(v,source,headers,first,last,x)
                if not right(c):
                    bad.append(('loan',b,first,last,c))
                    continue
                stats['exact delivered loan']+=1
                name=c['what']
                for zz in [dict(c,loan=i),dict(c,what=dict(name,text=name['var'])),dict(c,reborrow=False),
                           dict(c,what=dict(name,place=p)),dict(c,how='Mutable' if c['how']=='Shared' else 'Shared')]:
                    if right(zz):bad.append(('missed',b,i,zz))
                    else:stats['rejected']+=1
            stats['coercion']+=1
            stats['still restricted' if active else 'initial loan gone']+=1
            stats['previously visible end']+=len(prior[2][b,i])
            stats['retained end']+=len(ends[b,i])
            stats['tracked' if last.get('loan') is not None else 'untracked']+=1
            records.append([v['name'],b,first,last,old,new,active,prior[2][b,i],ends[b,i]])
    return k,stats,records,bad


if __name__=='__main__':
    counts=Counter()
    programs=Counter()
    examples={}
    problems={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for key,s,proof,bad in pool.map(one,sorted(paths),chunksize=12):
            counts.update(s)
            programs.update(x for x,n in s.items()if n)
            if proof:examples[key]=proof
            if bad:problems[key]=bad
    summary=dict(counts={k:[v,programs[k]]for k,v in counts.items()},issues=problems)
    print(after.name,'coercions',summary['counts'],'problems',len(problems))
    (after/'coercions.json').write_text(json.dumps(summary,indent=2)+'\n')
    (after/'coercions.json.gz').write_bytes(gzip.compress(json.dumps(examples,ensure_ascii=False).encode(),mtime=0))
    assert not problems
