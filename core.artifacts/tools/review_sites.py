"""Measure the source context of the still disputed decisions.

Counts include every contradiction in review. The subgroups describe
evidence, not additional exceptions. Link to the previous verdict using
the whole question key. Read each statement's local and point directly
from the typed reason and the independent events dump.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys

old,cur=map(Path,sys.argv[1:3])

def read(path):
    with (path/'instruction-proof.jsonl').open() as f:
        for line in f:
            category,group,k,mid,kind,form,q,why,_=json.loads(line)
            if category=='review':yield k,(group,mid,kind,form,q,why)

def variant(obj):
    return obj if isinstance(obj,str) else next(iter(obj or {}),'-')

def cases(r):
    for b,part in (r.get('proof') or {}).get('parts',[]):
        for c in part.get('causes',[]):yield b,c

def places(obj):
    if isinstance(obj,list):
        for v in obj:yield from places(v)
    elif isinstance(obj,dict):
        if 'text' in obj and isinstance(obj.get('place'),dict):yield obj['place']
        for v in obj.values():yield from places(v)

def inspect(job):
    k,items=job
    def get(folder,d='pages'):
        return json.loads(gzip.decompress((folder/d/(k+'.json.gz')).read_bytes()))
    prev=get(old,'truth-programs')
    previous=defaultdict(list)
    for i,msg,kind,form,grade,why,way,cause in prev['rows']:
        previous[i,form].append(grade)
    data=get(cur)
    w={x['body']:x for x in data['checks']['witnesses']}
    raw={x['body']:x for x in data['checks']['rustc']}
    def site(b,n):
        key='bb%d[%d]'%tuple(w[b]['locations'][n])
        return raw[b]['sites'][key]
    def category(b,p):
        local=str(p['local'])
        if local in w[b]['lifetimes']:
            c=w[b]['lifetimes'][local][0]
            if 'Keeper' in c:
                at=c['Keeper']['at']
                if at in w[b]['insertions'].values():return 'keeper on insertion'
                return 'keeper between same-row statements or internal'
            return variant(c)
        if local in w[b]['temporaries']:return 'temporary with no lifetime'
        return 'named'
    def classify(row,r):
        g,i,kind,form,q,why=row
        position=r.get('position')
        line=position[1] if position else None
        answer=r.get('translated') or []
        j=r.get('translated_index')
        caption=answer[j] if j is not None else {}
        claim=caption.get('claim',{})
        causes=list(cases(r))
        if g=='release of a loan':
            loan=claim.get('BorrowEnds',{}) if isinstance(claim,dict) else {}
            events=set()
            for b,c in causes:
                if 'End' not in c['fact'] or b not in w:continue
                x=w[b]['releases'][c['fact']['End']]
                if loan and x['loan'] not in loan['loans']:continue
                src=site(b,x['from'])
                anchor=site(b,c['at'])['line']
                branch='arm' if x['surviving'] else 'all'
                if src.get('macros'):branch+=' in macro'
                row='on row' if anchor==line else 'different row'
                condition='prefix' if caption.get('when') else 'arm' if c['arms'] else 'no condition'
                events.add(' / '.join((branch,row,condition)))
            return ' + '.join(sorted(events)) or 'no corresponding occurrence'
        if g in ('destination of an operand','passage endpoints','move building','origin and destination of a borrow'):
            names=set()
            for b,c in causes:
                if b not in w:continue
                v=c['data'].get('Event',{}).get('what',{}).get('Transfer')
                if not v:continue
                for p in places(v):
                    name=category(b,p)
                    if name!='named':names.add(name)
            if names:return ' + '.join(sorted(names))
            return 'caller' if 'caller@' in i or i.startswith('caller>') else 'no temporary'
        if g=='state at geometric junction':
            result=set()
            for b,c in causes:
                if 'Junction' not in c['fact'] or b not in w:continue
                cut=w[b]['insertions']
                spot='next gap' if cut.get(str(line+1))==c['at'] else 'prior gap' if cut.get(str(line))==c['at'] else 'neither gap'
                result.add(c['fact']['Junction']['change']+' / '+spot)
            return ' + '.join(sorted(result)) or 'no junction'
        if g in ('placement of scope exit','destruction and remaining value'):
            entries=set()
            for b,c in causes:
                if b not in w:continue
                e=c['data'].get('Event',{}).get('what',{})
                if 'Cleanup' in c['fact']:
                    x=w[b]['cleanup'][c['fact']['Cleanup']]
                    ty='part' if x['place']!=x['whole'] else 'whole'
                    z='exit' if x['jump'] is not None else 'normal'
                    if 'Destruction' in e:entries.add(' / '.join((ty,z,x['frequency'])))
                if 'Leaves' in e:
                    entries.add('same row' if site(b,c['at'])['line']==line else 'moved from another row')
            return ' + '.join(sorted(entries)) or 'other'
        return variant(claim)
    records=[]
    for row,status,r in items:
        g,i,kind,form,q,why=row
        assert r['file']==k and r['id']==i
        grades=previous.get((i,form),[])
        if grades:grades=' + '.join(sorted(set(grades)))
        else:grades='absent'
        records.append([g,q,classify(row,r),status,grades,k,i,why])
    return records

def main():
    base=Counter(read(old))
    now=Counter(read(cur))
    jobs=defaultdict(list)
    with (cur/'trace.jsonl').open() as trace,(cur/'instruction-proof.jsonl').open() as proof:
        for a,b in zip(proof,trace,strict=True):
            category,g,k,i,kind,form,q,why,_=json.loads(a)
            if category!='review':continue
            row=g,i,kind,form,q,why
            status='new'
            if base[k,row]:
                status='same'
                base[k,row]-=1
            jobs[k].append((row,status,json.loads(b)))
    assert sum(now.values())==sum(map(len,jobs.values()))
    totals=Counter();files=defaultdict(set);examples={}
    def add(keys,k,example):
        for key in keys:
            totals[key]+=1;files[key].add(k)
            examples.setdefault(key,example)
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(cur/'review-sites.jsonl').open('w') as f:
        for group in pool.map(inspect,jobs.items(),chunksize=5):
            for s in group:
                g,q,how,status,grades,k,i,why=s
                add([(g,'all'),(g,status),(g,'site',how),(g,'cause',q),(g,'site and cause',how,q),
                     (g,'changes',status,how),(g,'previous',status,grades),(g,'previous by cause',status,q,grades)],k,[k,i,why])
                print(json.dumps(s,ensure_ascii=False),file=f)
    for (k,(g,i,kind,form,q,why)),n in base.items():
        for _ in range(n):add([(g,'gone')],k,[k,i,why])
    out=defaultdict(list)
    for tag,n in totals.most_common():
        g,role,*sub=tag
        out[g].append([role,sub,n,len(files[tag]),examples[tag]])
    (cur/'review-sites.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
    for g,rows in out.items():
        outline=', '.join(f'{s} {n}/{p}'for s,_,n,p,_ in rows if s in ('all','same','new','gone'))
        cases=', '.join(f'{detail[0]} {n}/{p}'for s,detail,n,p,_ in rows if s=='site')
        print(g,outline,'where',cases)

if __name__=='__main__':main()
