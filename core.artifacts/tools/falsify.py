"""Challenge the exceptions in account_strict.py, after the independent judge.

Usage: python3 -IB falsify.py VERDICTS WITNESSES --check-instructions
Keep each MIR, verdict form and cause fixed. Plant a false claim in a copy
of the evidence seen by the accounting step. A false claim must go to review.
Tests of the judge itself are run separately with its blindness command.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import copy,gzip,json,os,re,sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
import account_strict as checks
assert checks.instructions

def visit(x):
    if isinstance(x,dict):
        yield x
        for v in x.values():yield from visit(v)
    elif isinstance(x,list):
        for v in x:yield from visit(v)

def substitute(x,was,now):
    assert was!=now
    for q in visit(x):
        if q==was:
            q.clear()
            q.update(copy.deepcopy(now))

def written_only(d,args):
    """Find real changes whose place isn't read anywhere on the source line."""
    compiler,locations,_,_=args
    marks=d['checks']['marks']
    for mid,j in marks['elements']:
        if ':dot:' not in mid:continue
        m=marks['list'][j]
        for b,c in checks.cases({'proof':m['reason']}):
            op=c['data'].get('Event',{}).get('what',{}).get('Change')
            if not op:continue
            what=op['what']
            p=what.get('place')
            if not p:continue
            raw=compiler[b]
            at=locations[b][c['at']]
            row=raw['sites']['bb%d[%d]'%tuple(at)]['line']
            here=[e for e in raw['events'] if e.get('place')==p and
                  raw['sites']['bb%d[%d]'%tuple(e['at'])]['line']==row]
            if any(e['k'] in ['Copy','Move','Borrow'] for e in here):continue
            if not any(e['at']==at and e['k']=='Assignment' for e in here):continue
            claim=next((x for x in d['claims'].get(mid,[]) if
                        x['claim'].get('Changes',{}).get('what')==what),None)
            if claim:yield mid,b,row,c,claim

def plant(row,group,proof,d,args,choices):
    r=copy.deepcopy(row)
    b,c=next(checks.cases(r))
    compiler,locs,_,_=args
    raw=compiler[b]
    if group=='read and write on one mark':
        pair=next(choices,None)
        if not pair:return
        mid,b,line,change,claim=pair
        what=claim['claim']['Changes']['what']
        inspect={'discriminant':False,'what':what}
        action=copy.deepcopy(change)
        action['data']['Event']['what']={'Inspect':inspect}
        read=dict(claim,claim={'Reads':inspect})
        r.update(id=mid,body=compiler[b]['name'],page=[read,claim],translated=[read,claim],
                 translated_index=0,position=[what['text'],line,line,'dot'],
                 proof={'parts':[[b,{'causes':[action,change]}]]},
                 judged=[compiler[b]['name']],why=f"{what['text']} is written on L{line}",
                 text=f"This line reads {what['text']}.",parts={})
        change=['add a read beside a pure write',b,locs[b][change['at']],what]
    elif group=='discriminant and move on one mark':
        b,line,was,facts=proof
        payload=facts['move'][0]
        if was==payload:return
        assert not any(e['at']==facts['read'] and e.get('input')==payload and e.get('op')=='Discriminant'
                       for e in compiler[b]['events'])
        substitute(r,was,payload)
        change=['read discriminant of payload',was,payload]
    elif group=='different declaration':
        name,was,choices=proof
        other=choices[0]
        before={'local':was[0],'projection':[]}
        after={'local':other[0],'projection':[]}
        line=r['position'][1]
        assert all(e.get('place')!=after or e['k'] not in ['Copy','Move'] or
                   raw['sites']['bb%d[%d]'%tuple(e['at'])]['line']!=line for e in raw['events'])
        substitute(r,before,after)
        r['parts']['x0'][1]=other
        change=['use the inactive declaration',was,other]
    elif group=='compiler raw pointer type':
        p,ty=proof
        others=[{'local':s,'projection':[]} for s,v in enumerate(raw['vars'])
                if v.get('names') and not re.match(r'\*(?:mut|const) ',v['ty'])]
        if not others:return
        after=others[0]
        substitute(r,p,after)
        change=['call a non-pointer a raw pointer',p,after,raw['vars'][after['local']]['ty']]
    elif group=='direct guard store to the named holder':
        b,at,loan,source,dest,kind=proof
        assert not any(e['k']=='Borrow' and e['at']==at and e['store']==source for e in compiler[b]['events'])
        substitute(r,dest,source)
        change=['put the guard borrow in the wrong place',dest,source]
    elif group in ('untracked reference instruction','reference made for a guard',
                   'kind 13 names no unused holder','judge names predecessor',
                   'no longer live at entry of arm'):
        # Reverse the mode everywhere, including copies in adjacent reasons.
        for q in visit(r):
            if 'how' in q and q['how'] in ('Shared','Mutable'):
                q['how']='Mutable' if q['how']=='Shared' else 'Shared'
        change=['reverse the borrow mode']
    else:raise ValueError(group)
    assert r['page']!=row['page'] or r['id']!=row['id'],(group,row['file'],change)
    return r,change

def trial(job):
    key,items=job
    d=json.loads(gzip.decompress((checks.evidence/'pages'/(key+'.json.gz')).read_bytes()))
    args=checks.context(d)
    choices=written_only(d,args)
    for_marks=[]
    for x in items:
        status,group,proof=checks.decide(x,*args)
        if status!='measurement':continue
        y=plant(x,group,proof,d,args,choices)
        if y is None:
            for_marks.append((group,'no separate example',[key,x['id']]))
            continue
        r,change=y
        decision,by,other=checks.decide(r,*args)
        for_marks.append((group,decision,[key,r['id'],change,by,other]))
    return for_marks

if __name__=='__main__':
    items=defaultdict(list)
    for line in (checks.root/'trace.jsonl').open():
        r=json.loads(line)
        items[r['file']].append(r)
    stats=Counter()
    pages=defaultdict(set)
    examples={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for results in pool.map(trial,items.items(),chunksize=4):
            for group,status,data in results:
                for k in ('all',group):
                    stats[k,status]+=1
                    pages[k,status].add(data[0])
                examples.setdefault(group+' '+status,data)
    summary={k:{v:[stats[k,v],len(pages[k,v])] for v in ('review','measurement','no separate example')}
             for k in sorted({g for g,s in stats})}
    (checks.root/'falsified.json').write_text(json.dumps(
        dict(cases=summary,examples=examples),indent=2,ensure_ascii=False)+'\n')
    for k,n in summary.items():print(k,n)
    assert len(summary)>=11 and all(n['review'][0] and not n['measurement'][0] for n in summary.values())
