"""Follow changed verdicts back to the same declaration and MIR operation.

Use the original verdict files, and the pages used for the first set of
witnesses. Never compare pictures. Match counted questions one-for-one.
"""
from collections import defaultdict,Counter
from pathlib import Path
import sys,json,gzip,re
old,new,pages=map(Path,sys.argv[1:4])
groups=['state at geometric junction','target and holders of a loan','branch condition']

def read(folder):
    with (folder/'trace.jsonl').open() as trace,(folder/'instruction-proof.jsonl').open() as f:
        for line,record in zip(trace,f,strict=True):
            data=json.loads(record)
            if data[0]!='review':continue
            r=json.loads(line)
            assert r['id']==data[3]
            yield tuple(data[1:-1]),r

def causes(x):
    for b,z in (x.get('proof') or {}).get('parts',[]):
        for c in z['causes']:yield b,c

def address(c):
    return (c['at'],json.dumps(c['fact'],sort_keys=True))

def row(mid):
    return int(re.search(r'@L(\d+)',mid)[1])

def column(m):
    return (m.get('on') or {}).get('Column',{}).get('hash') if isinstance(m.get('on'),dict) else None

def inspect(p):
    checks=json.loads(gzip.decompress((pages/'pages'/(p+'.json.gz')).read_bytes()))['checks']
    marks=checks['marks']
    keys=defaultdict(list)
    lookup=defaultdict(list)
    for mid,i in marks['elements']:
        m=marks['list'][i]
        mid=mid.replace('\ue000','')
        if '@L' not in mid:continue
        for b,c in causes({'proof':m['reason']}):
            keys[b,address(c)].append((mid,c))
            lookup[b,column(m),row(mid),str(m['kind'])].append((mid,c))
    return keys,lookup

def state(c):
    a=c['data'].get('State')
    return a.get('Here',{}) if isinstance(a,dict) else {}

def compare(r,keys,at):
    mid=r['id']
    h=column(r)
    for b,c in causes(r):
        drop=c['data'].get('Event',{}).get('what',{}).get('Destruction')
        if drop:
            for old_id,x in keys[b,address(c)]:
                if row(mid)!=row(old_id):continue
                event=x['data'].get('Event',{})
                if event.get('what',{}).get('Destruction')==drop:
                    if not event.get('when') and c['data']['Event'].get('when'):
                        return 'same destruction, condition newly visible',old_id
                    return 'same destruction fact at same row',old_id
            return 'changed location of destruction',None
    for b,c in causes(r):
        if not state(c):continue
        here=at[b,h,row(mid),str(r['mark'])]
        same=keys[b,address(c)]
        prev=[(i,x) for i,x in same if row(i)==row(mid)]
        for i,x in prev:
            if x['data']==c['data']:return 'unchanged state on same line',i
        if 'Junction' in c['fact'] and not prev:
            for i,x in here:
                if 'End' in x['fact']:return 'new junction where end previously stood',i
            if same:return 'junction moved from other row',same[0][0]
            return 'new junction',None
        for i,x in prev or same or here:
            was,now=state(x),state(c)
            if 'Lent' in was and 'Lent' in now:
                before,after=was['Lent'],now['Lent']
                if before['loan']['loan']==after['loan']['loan']:
                    if before['loan']['what']!=after['loan']['what']:return 'same loan, corrected subject',i
                    if before['by']!=after['by']:return 'same loan, changed holders',i
                    if before['line']!=after['line']:return 'same loan, changed end',i
                    return 'same loan, changed force or row',i
                return 'changed active loan',i
        return 'changed state',here[0][0] if here else None
    return 'other',None

def main():
    before=Counter(k for k,x in read(old))
    seen=Counter()
    programs=defaultdict(set)
    examples={}
    inspections={}
    def add(k,p,x,detail=None):
        programs[k].add(p)
        seen[k]+=1
        examples.setdefault(k,[p,x,detail])
    for tag,r in read(new):
        group,p,i,k,f,c,w=tag
        if group not in groups:continue
        add((group,'now'),p,i)
        if before[tag]:
            before[tag]-=1
            add((group,'same verdict'),p,i)
            continue
        if p not in inspections:inspections[p]=inspect(p)
        what,was=compare(r,*inspections[p])
        add((group,what),p,i,[was,f,c,w])
    for tag,n in before.items():
        group,p,i,*_=tag
        if group in groups:
            for _ in range(n):add((group,'previous verdict gone or changed'),p,i)
    summary={}
    for group in groups:
        summary[group]={k:[seen[g,k],len(programs[g,k])] for g,k in seen if g==group}
        print(group,', '.join(f'{k} {n}/{p}' for k,(n,p) in summary[group].items()))
    examples={g+' / '+k:v for (g,k),v in examples.items()}
    (new/'changes.json').write_text(json.dumps(dict(cases=summary,examples=examples),indent=2,ensure_ascii=False)+'\n')

if __name__=='__main__':main()
