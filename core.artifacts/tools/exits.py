"""Check the disposition of changed exits against the SAME compiler instruction.

A local jump can finish before an enclosing scope end. Count moves of
an exit separately from removed duplicates. Verify that a lost caption
still has its exact place and drop/leave instruction accounted for.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys

before,after=map(Path,sys.argv[1:3])

def collect(doc):
    checks=doc['checks']
    tables={b['body']:b for b in checks['witnesses']}
    raw={b['body']:b for b in checks['rustc']}
    actions=defaultdict(list)
    marks=checks['marks']
    for mid,id in marks['elements']:
        m=marks['list'][id]
        if m['kind']!='Dot':continue
        for b,part in m['reason']['parts']:
            if b not in tables:continue
            for c in part['causes']:
                event=c['data'].get('Event',{}).get('what',{})
                at=tuple(tables[b]['locations'][c['at']])
                if 'Destruction' in event:
                    w=tables[b]['cleanup'][c['fact']['Cleanup']]
                    place=w['place']
                    state=w['frequency']
                    kind='destructor' if w['destructor'] else 'drop'
                    jump=w['jump']
                    if jump!=None:jump=tables[b]['locations'][jump]
                elif 'Leaves' in event:
                    kind='scope'
                    place=event['Leaves']['what']['place']
                    state='leaves'
                    jump=None
                else:continue
                code=raw[b]['sites']['bb%d[%d]'%at]['line']
                where=raw[b]['name'],kind,at,json.dumps(place,sort_keys=True),code
                cell=mid,m['rows'][0],state
                actions[where].append((cell,jump))
    return actions

def run(key):
    def get(folder):
        return collect(json.loads(gzip.decompress((folder/'pages'/(key+'.json.gz')).read_bytes())))
    first,last=get(before),get(after)
    seen=Counter();examples={};changes=[]
    def note(k,values):
        seen[k]+=1
        examples.setdefault(k,[key,values])
    for loc in first.keys()|last.keys():
        a,d=first[loc],last[loc]
        if a==d:continue
        name,kind,at,p,row=loc
        label=[key,*loc,a,d]
        changes.append(label)
        if not d:note('missing '+kind,label)
        elif not a:note('new '+kind,label)
        else:
            retained=Counter((t,s) for (_,t,s),j in d)
            for (_,pos,state),jump in a:
                if retained[pos,state]:
                    retained[pos,state]-=1
                    continue
                if any(s==state for (_,_,s),j in d):
                    note(kind+(' duplicate' if len(a)>len(d) else ' displaced'),label)
                    if not any(t==row for (_,t,s),j in d):
                        note(kind+' retained away from source',label)
                else:note(kind+' other decision',label)
            if len(d)>len(a):note('more '+kind,label)
    return seen,examples,changes

if __name__=='__main__':
    keys=sorted(json.loads((after/'sources.json').read_bytes()))
    total=Counter();files=Counter();examples={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(after/'exits.jsonl').open('w') as f:
        for counts,samples,rows in pool.map(run,keys,chunksize=6):
            total.update(counts)
            files.update(counts.keys())
            for k,v in samples.items():examples.setdefault(k,v)
            for x in rows:print(json.dumps(x,ensure_ascii=False),file=f)
    stats={k:[n,files[k]] for k,n in total.most_common()}
    (after/'exits.json').write_text(json.dumps(dict(cases=stats,examples=examples),indent=2,ensure_ascii=False)+'\n')
    print(before.name,'to',after.name,'changes by exit instruction among',len(keys),'programs, cases/programs',
          ', '.join(f'{k} {n}/{m}'for k,(n,m)in stats.items()))
