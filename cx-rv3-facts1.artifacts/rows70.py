"""Read the actual pointer words and dump the MIR behind each P1 handoff.
Keep handoff keys for triage only. A difference never implies new credit."""
from pathlib import Path
from collections import defaultdict,Counter
from read import get
import csv,json,os,runpy,sys,re
B=Path(os.environ["B"])
inbox=Path(os.environ['I'])
M=runpy.run_path(str(Path(__file__).with_name("order67-mir.py")))
prev,tag=sys.argv[1:3]
def key(r):
    return r['program'],int(r['body']),int(r.get('index', r.get('event')))
def table(path):
    with path.open() as f:
        return list(csv.DictReader(f,delimiter='\t'))
skip={key(x)for x in table(inbox/'74-withdrawn-handoffs.tsv')}
groups=defaultdict(list)
for folder in ("71-astra-p1","76-astra-p1"):
    for name in sorted((inbox/folder).glob("c*-handoff.tsv")):
        for row in table(name):
            if row['priority']!='P1' or key(row) in skip:continue
            groups[name.name.split('-')[0],*key(row)[:2]].append(row)

counts=defaultdict(Counter)
for (batch,file,owner),issues in groups.items():
    b,dump=M['fetch'](dict(file=file,body=owner),prev)
    edges=M['successors'](dump)
    name=file+'.z'
    initial=get(B/('hit-'+prev)/name)['list']
    current=get(B/('hit-'+tag)/name)['list']
    earlier={prev: initial}
    targets={}
    resources=[]
    for r in issues:
        places=[]
        for loc in r["point"].split('→'):
            assert re.fullmatch(r"bb[0-9]+\[[0-9]+\]",loc),r
            pos=M['D']['bb'](loc)
            if places and pos not in edges[places[-1]]:
                raise AssertionError((file,owner,r['point'],places[-1],dump.code[places[-1]]))
            places.append(pos)
        cited=[]
        for item in r['target'].split(' | '):
            i,mark=item.split(' ',1)
            k=int(i)
            node,old=initial[k]
            other,cur=current[k]
            assert node == other
            assert old['id']==cur['id']==mark and old['hit'] and cur['hit'],(file,k,mark,old,cur)
            targets[k]=dict(target=k,node=node,id=mark,hit=cur['hit'],before=old['words'],after=cur['words'])
            cited.append(k)
        for origin in (prev, "v67b", "v68d"):
            if origin not in earlier:
                earlier[origin]=get(B/("hit-"+origin)/name)['list']
            raw=earlier[origin]
            if (all(raw[k][1]['id']==targets[k]['id'] and raw[k][1]['hit']for k in cited) and
                    any(all(r[col]==' | '.join(raw[k][1]['words'][style] for k in subset)
                            for style,col in enumerate(('explain','brief')))
                        for subset in (cited, list({tuple(raw[k][1]['words']):k for k in cited}.values())))):
                break
        else:raise ValueError((file,r['target'],r['brief']))
        counts[batch]["verified on "+origin]+=1
        for k in cited:targets[k]['handoff']=raw[k][1]['words']
        changed=[k for k in cited if targets[k]['before']!=targets[k]['after']]
        counts[batch]['keys']+=1
        counts[batch]['with changed target']+=bool(changed)
        counts[batch]['changed since handoff']+=any(targets[k]['handoff']!=targets[k]['after'] for k in cited)
        resources.append(dict(origin=origin,index=int(r['index']),reason=r['reason'],point=r['point'],
                              code=[dump.code[p]for p in places],cited=cited,changed=changed))
    counts[batch]['bodies']+=1
    counts[batch]['targets']+=len(targets)
    counts[batch]['changed targets']+=sum(t['before']!=t['after'] for t in targets.values())
    print(json.dumps(dict(group=batch,file=file,body=owner,name=b['name'],sources=resources,targets=targets),
                     ensure_ascii=False))
for batch,c in counts.items():
    print(batch,dict(c),file=sys.stderr)
print('total',dict(sum(counts.values(), Counter())),file=sys.stderr)
