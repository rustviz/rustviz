"""Partition row mismatches by where the marker and the projected stroke diverge.

Never subtract mismatches. Keep a program and literal counterexample with each
class. "Probe" requires the compiler's note on the inserted statement itself.
"""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys

source, markers=map(Path,sys.argv[1:3])
ops=['read','mut','move','assign']
moved=set()
if (markers/'reread.jsonl').exists():
    for x in (markers/'reread.jsonl').open():
        p,r,v,op,ok,errors,stable=json.loads(x)
        if (op=='move' and stable and any(k=='E0382' and any(s[0]==r and
            'previous iteration' in (s[2] or '') for s in spans) for k,_,spans in errors)):
            moved.add((p,r,v))

rows=defaultdict(list)
for l in (source/'comparison.jsonl').open():
    item=json.loads(l)
    rows[item[1]].append(item)
totals=defaultdict(lambda:defaultdict(list))
sample={}
log=(source/'classified.jsonl').open('w')
for path,issues in rows.items():
    table=markers/'states'/(path+'.json')
    seen=defaultdict(list)
    if table.exists():
        for r,fn,n,candidates in json.loads(table.read_bytes()):
            for v in candidates: seen[r,v[0]].append((fn,v))
    graph={}
    for b in json.loads((source/'tables'/(path+'.json')).read_bytes())['bodies']:
        points=[]
        before=Counter()
        edges=[]
        for l in b['graph'].splitlines():
            x=l.split('\t')
            if x[0]=='N': points.append((int(x[1]),x[3]))
            if x[0]=='E':
                i,j=int(x[1]),int(x[2])
                before[j]+=1
                edges.append((i,j))
        graph[b['name']]=(points,before,edges)
    for item in issues:
        kind,_,r,name,op,code,claim,fn,decl,span,fields,n,e,reply=item
        matches=seen[r,name]
        own=[v for body,v in matches if body==fn]
        closest=max(own,key=lambda v:(v[1],v[2])) if own else None
        points,before,edges=graph[fn]
        if op=='move' and (path,r,name) in moved: why='probe moved itself in loop'
        elif not table.exists(): why='marker copy missing'
        elif matches and not own: why='different body'
        elif closest is None: why='no marker binding'
        elif decl!=closest[1]: why='different declaration'
        elif closest[3][ops.index(op)]!=(not reply): why='shared with point check'
        elif kind!='state' and any(a[0]=='state' and a[2:7]==item[2:7] and a[7:10]==item[7:10] for a in issues)==False:
            why='words disagree with chosen point'
        elif n>=len(points): why='no such point'
        elif before[n]>1: why='on the way into a join'
        elif points[n][0]!=r: why='different row '+points[n][1]
        else: why='same row '+points[n][1]
        totals[kind][why].append(path)
        extra=(why,item,closest,points[n] if n<len(points) else None)
        sample.setdefault(kind+'/'+why,extra)
        print(json.dumps(extra,separators=(',',':')),file=log)
summary={k:{why:[len(v),len(set(v))] for why,v in causes.items()} for k,causes in totals.items()}
(source/'causes.json').write_text(json.dumps(dict(classes=summary,examples=sample),sort_keys=True,indent=2)+'\n')
for k,v in sorted(summary.items()):
    print(source.name,k,sum(n for n,_ in v.values()),len(v),'groups (cases/programs):',', '.join(f'{x} {n}/{p}' for x,(n,p) in sorted(v.items())))
