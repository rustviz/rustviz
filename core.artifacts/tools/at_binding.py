"""Compare the line with rustc for exactly the declaration that was asked.

The marker copy supplies HIR identities and descriptions of the adjacent
instructions. The words and flags are from the untouched copy. Keep both
the original comparison (by spelling) and the classification by binding.
"""
import collections, gzip, json, os, re, sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from collections import Counter,defaultdict

questions, pages, markers, moves=map(Path,sys.argv[1:5])
moved=set()
for line in (moves/'reread.jsonl').open():
    path,r,name,op,ok,errors,stable=json.loads(line)
    if op=='move' and stable and any(k=='E0382' and any(s[0]==r and
        'previous iteration' in (s[2] or '') for s in spans) for k,_,spans in errors):
        moved.add((path,r,name))
OPS=['read','mut','move','assign']
KNOWN={'E0381','E0382','E0499','E0502','E0503','E0505','E0506','E0500','E0501','E0524'}


def key(place):
    if not place:return None
    r,col,form,uses=place
    return (r,col,form,tuple((op,re.sub('t₍[0-9]+₎','_',s)) for op,s in uses))


def one(item):
    prog=item['program']
    evidence=markers/'states'/(prog+'.json')
    original=pages/'tables'/(prog+'.json')
    counts=Counter()
    issues=[]
    if not original.exists():return prog,{'no page':1},[]
    lookups={}
    sites={}
    if evidence.exists():
        for fn,row,name,ident in json.loads(evidence.with_suffix('.lookup').read_bytes()):
            lookups[fn,row,name]=ident
        for row,fn,n,vs,col,arms,around in json.loads(evidence.read_bytes()):
            sites[fn,row]=(n,vs,col,arms,around)
    rows={int(k):v for k,v in item.get('lines',{}).items()}
    covered=set()
    labels=set()
    for body in json.loads(original.read_bytes())['bodies']:
        fn=body['name']
        types=[]
        incoming=Counter()
        edges=[]
        for line in body['graph'].splitlines():
            part=line.split('\t')
            if part[0]=='N':types.append(part[3])
            if part[0]=='E':
                i,j=map(int,part[1:3])
                edges.append((i,j))
                incoming[j]+=1
        instructions=body['instructions']
        for a,b,slot,name,decl,n,e,flags,sentence,strokes in body['positions']:
            claim=sentence['claim'] if sentence else {}
            if not sentence:counts['without words']+=1
            if claim=='OtherPathBeside':
                counts['dashed']+=1
                continue
            counts['solid']+=1
            tag,data=next(iter(claim.items()),(None,None))
            expected={}
            if tag in ('MovedOut','NoValue'):expected['read']=False
            if tag=='Borrowed':
                if data['how']=='Shared':expected.update(read=True,mut=False,assign=False)
                else:expected.update(read=False,mut=False)
            if tag=='Reserved':expected['read']=True
            mine=body['bindings'].get(str(slot))
            for row in range(a+1,b+1):
                q=rows.get(row)
                if not q or name not in q['vars'] or q['unreachable']:continue
                labels.add((row,name))
                got=lookups.get((fn,row,name.split('.')[0]))
                here=sites.get((fn,row))
                if not evidence.exists():match='probe failed'
                elif not here:match='different body'
                elif got is None:match='unresolved name'
                elif mine is None:match='no HIR column'
                elif got!=mine:match='different declaration'
                else:
                    match='bound'
                    covered.add((row,name))
                counts['point '+match]+=1
                for op,reply in q['vars'][name].items():
                    at=[x for x in reply if x[1]=='here']
                    if reply and (not at or at[0][0] not in KNOWN):
                        counts['other error' if at else 'error elsewhere']+=1
                        continue
                    code=at[0][0] if at else 'accepted'
                    conflict=flags[OPS.index(op)]!=bool(not reply)
                    problem=[]
                    if conflict:problem.append('state')
                    else:counts['state agree '+match]+=1
                    if op in expected:
                        if expected[op]!=bool(not reply):problem.append('word')
                        else:counts['word agree '+match]+=1
                    elif op=='read' and at:problem.append('unexplained-read')
                    if not problem:continue
                    why=match
                    prior=after=marker=None
                    if match=='bound':
                        m,vs,col,arms,(prior,after)=here
                        marker=[v for v in vs if v[0]==name and col.get(str(v[2]))==mine]
                        current=key(instructions[n])
                        before={key(i) for i in prior}
                        nexts={key(i) for i in after}
                        last=key(instructions[edges[e][0]]) if e!=None and edges[e][0]<len(instructions) else None
                        if op=='move' and (prog,row,name) in moved:why='probe met itself in loop'
                        elif not conflict:why='word disagrees with chosen instruction'
                        elif marker and all(v[3][OPS.index(op)]!=(not reply) for v in marker):why='point also disagrees'
                        elif n<len(types) and incoming[n]>1 and e is not None:why='one input of join'
                        elif current in nexts:why='same next '+types[n]
                        elif current in before:why='before previous '+types[n]
                        elif last in nexts:why='after next '+types[n]
                        elif current[0]==row:why='same row '+types[n]
                        else:why='other row '+types[n]
                    for p in problem:
                        counts[p+' '+why]+=1
                        counts['raw '+p]+=1
                        if match=='bound':counts['exact '+p]+=1
                        issues.append([p,why,prog,row,name,op,code,tag,fn,decl,[a,b],n,e,mine,got,prior,after,marker,flags,data,reply])
    for r,info in rows.items():
        for v,answer in info['vars'].items():
            if info['unreachable']:counts['q unreachable']+=1
            elif (r,v) in covered:counts['q matched']+=1
            elif (r,v) in labels:counts['q other binding']+=1
            else:counts['q no solid line']+=1
    return prog,counts,issues


if __name__=='__main__':
    with gzip.open(questions,'rt') as f:items=[json.loads(l) for l in f]
    all_counts=Counter()
    programs=Counter()
    with (pages/'exact.jsonl').open('w') as log, ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for prog,counts,issues in pool.map(one,items,chunksize=10):
            all_counts.update(counts)
            programs.update(counts.keys())
            for issue in issues:print(json.dumps(issue,separators=(',',':')),file=log)
    total={k:[v,programs[k]] for k,v in sorted(all_counts.items())}
    (pages/'exact.json').write_text(json.dumps(total,indent=2,sort_keys=True)+'\n')
    for kind in ['raw','exact','q','point','state','unexplained-read','word']:
        sums={k[len(kind)+1:]:v for k,v in total.items() if k.startswith(kind+' ') and ' agree ' not in k}
        print(pages.name,kind,len(sums),'groups (cases/programs)',', '.join(f'{k} {n}/{m}' for k,(n,m) in sums.items()))
