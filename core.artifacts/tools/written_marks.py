"""Recompute the questions a mark can answer from the written boundaries.
Only the test build exports the edges, cuts and instruction numbers.
Rows do not select a release. All graph walks below are independent of the
walks that created the Rust table. The inserted-marker proof checks the cuts.
"""
from collections import Counter,defaultdict,deque
from concurrent.futures import ProcessPoolExecutor
import argparse,gzip,json,os
from pathlib import Path

def inspect(pair):
    root,key=pair
    doc=json.load(gzip.open(root/'pages'/(key+'.json.gz')))
    return inspect_document(key,doc)

def inspect_document(key,doc):
    info=doc['checks']
    marks=info['marks']
    counts=Counter()
    examples={}
    failures=[]
    nested=[]
    def note(kind,why):
        counts[kind]+=1
        examples.setdefault(kind,[key,why])
        if kind.startswith('error'):failures.append([key,kind,why])
    tables={}
    for w in info['witnesses']:
        body=w['body']
        edges=w['edges']
        incoming=defaultdict(set)
        nexts=defaultdict(list)
        for e,(left,right) in enumerate(edges):
            incoming[right].add(e)
            nexts[left].append((e,right))
        front=set()
        lines={}
        ops=w['operations']
        for i,(first,last,points,ways,extra) in enumerate(w['cuts']):
            front.update(ways)
            for z in range(first,last+1):
                if z in lines:note('error duplicated position',[body,z])
                lines[z]=i
            if any(edges[e][1] not in points for e in ways):note('error unrelated entrance',[body,i])
            for p in points:
                entrances=incoming[p].intersection(ways)
                if entrances!=incoming[p]:
                    note('partial join',[body,i,p])
                    if extra:note('additional analysis edge',[body,i,p,extra])
        if set(lines)!=set(w['gaps']):note('error wrong rows',body)
        for i,(entry,after,arms,points,exits) in enumerate(ops):
            note('operations',[body,i])
            members=set(points)
            observed={e for n in members for e,m in nexts[n] if m not in members}
            if observed!=set(exits):note('error boundary',[body,i])
            if after is not None and after==entry:note('error same gap',[body,i])
        # Flood back from each *edge* in a cut. A cycle is observable
        # precisely when it can still reach some cut on a later pass.
        leads=set(front)
        work=deque(leads)
        while work:
            src=edges[work.popleft()][0]
            for prev in incoming[src].difference(leads):
                leads.add(prev)
                work.append(prev)
        for n,r in enumerate(w['releases']):
            ok=r['edge'] in leads
            note('exit to gap' if ok else 'exit to no gap',[body,n])
            if ok!=r['cause']['visible']:note('error exit classification',[body,n])
        pending=defaultdict(set)
        for n,e,s,v,live in w['pending']:
            if e not in front or not (live and v['stored'] and v['present'] and not v['absent'] and not v['partial']):
                note('error resumed after loss',[body,n,e,s])
            note('resumed operands',[body,n,e,s])
            pending[n].add(e)
        def reaches(a,b,resume):
            todo=[a]
            seen=set(todo)
            while todo:
                n=todo.pop()
                for e,q in nexts[n]:
                    if e in front and e not in resume:continue
                    if q==b:return True
                    if q not in seen:
                        seen.add(q)
                        todo.append(q)
            return False
        checked=set()
        for via in w['routes']:
            for n,q in zip(via,via[1:]):
                if (n,q) in checked:continue
                checked.add((n,q))
                name='inside operation'
                if not reaches(n,q,set()):
                    name='through live operand' if reaches(n,q,pending[n]) else 'error discontinuous operand'
                note(name,[body,n,q])
        tables[body]=(w,lines,incoming,leads)
    for mid,ix in marks['elements']:
        item=marks['list'][ix]
        conditions=[]
        for body,part in item['reason']['parts']:
            if body not in tables:continue
            w,lines,incoming,leads=tables[body]
            # One stretch can cross several statement boundaries.
            # First prove that its compiler reasons jointly cover the
            # entire interval, without a gap or overlap. Each reason
            # must then explain *every* row of its own section.
            sections=[c for c in part['causes'] if 'Line' in c['fact']]
            if sections:
                a,b=item['rows']
                cursor=a
                for c in sections:
                    x,y=c.get('interval',(a,b))
                    if x!=cursor or x>=y or y>b or c['data']!=sections[0]['data']:
                        note('error line partition',[mid,body,a,b,cursor,x,y])
                    cursor=y
                if cursor!=b:note('error missing suffix',[mid,body,cursor,b])
            for r in part['causes']:
                fact=r['fact'];data=r['data']
                if 'End' in fact:
                    idx=fact['End']
                    if w['releases'][idx]['edge'] not in leads:note('error invisible end',[mid,body,idx])
                    else:note('visible end',[mid,body,idx])
                if 'Line' in fact and 'Here' in data['State']:
                    a,b=r.get('interval',item['rows'])
                    slot,at=fact['Line']
                    if a>=b:note('error empty claim',mid)
                    for z in range(a+1,b+1):
                        if z not in lines:
                            note('error claim between gaps',[mid,body,z])
                            continue
                        idx=lines[z]
                        first,last,points,ways,extra=w['cuts'][idx]
                        n=r['at']
                        if n not in points:note('error wrong gap',[mid,body,z,n,points])
                        entries=incoming[n].intersection(ways)
                        want={'Before':n}
                        if entries and entries!=incoming[n]:
                            want={'Along':next(iter(entries))} if len(entries)==1 and not extra else {'Entering':[idx,n]}
                        if at!=want:note('error side',[mid,body,z,want,at])
                        else:note('statement state',[mid,body,z,at])
                if 'Event' in data:
                    event=data['Event']
                    options=[w['arms'][a] for a in r['arms']]
                    if 'may' in event:
                        lanes={None,'When ? succeeds','When ? returns early','On each pass','After the last pass'}
                        if event['when'] not in lanes or any('condition' in a or a['lane'] not in lanes for a in options):
                            note('error condition in event',[body,mid,r])
                        note('possible event' if event['may'] else 'plain event',[mid,body,fact])
                        continue
                    row=item['rows'][0]
                    here=[v for v in options if row in v['ambiguous']]
                    if not here:here=[v for v in options if r['row'] in v['ambiguous']]
                    # Count distinct decisions for a single event. A dot
                    # carrying events on two arms is a different question.
                    if len({v['group'] for v in here})>=2:
                        conditions.append([body,r['fact'],[v['condition'] for v in here],event['when']])
        if conditions:
            kind=item['kind']
            if not isinstance(kind,str):kind=next(iter(kind))
            note('needs two or more conditions',mid)
            note('multiple '+kind,mid)
            nested.append([key,mid,item['rows'],conditions])
    return key,counts,examples,failures,nested

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('root',type=Path)
    root=p.parse_args().root
    keys=sorted(json.loads((root/'sources.json').read_bytes()))
    counts=Counter()
    files=Counter()
    examples={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as jobs, (root/'written-errors.jsonl').open('w') as bad,(root/'multi.jsonl').open('w') as two:
        for key,cases,samples,issues,nested in jobs.map(inspect,((root,k) for k in keys),chunksize=6):
            counts.update(cases)
            files.update(cases.keys())
            for kind,eg in samples.items():examples.setdefault(kind,eg)
            for obj in issues:print(json.dumps(obj,ensure_ascii=False),file=bad)
            for obj in nested:print(json.dumps(obj,ensure_ascii=False),file=two)
    stats={k:[v,files[k]]for k,v in sorted(counts.items())}
    (root/'written.json').write_text(json.dumps(dict(cases=stats,examples=examples),indent=2,ensure_ascii=False)+'\n')
    print(root.name,'written places',len(keys),'programs, cases/programs',', '.join(f'{k} {v}/{n}'for k,(v,n)in stats.items()))
    if any(k.startswith('error') for k in counts):raise SystemExit(1)
