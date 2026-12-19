"""Trace receipt movements on the same rendered target.

changed-claims reads each exact quoted word sequence using the two sets
of offsets. Require all remaining fields to match. For a displaced path
heading require an exact match to the proof pair whose unshortened
explanation (in both styles) was independently conserved in ordered66-delta.
Does not award any coverage.
"""
from collections import Counter,defaultdict
import json,sys
from read import Path,get,ET,os

def overlay(program,call,dot):
    if ":call:" not in call or ":dot:" not in dot:return
    readings=[browser.get((program,k))for k in (call,dot)]
    if not all(readings):return
    result=[]
    for tag,side in zip(sys.argv[3:5],["old","new"],strict=True):
        x,y=[v[side]for v in readings]
        if x['words']!=y['words']or not x.get('hit')or not y.get('hit'):return
        svg=get(Path(os.environ["B"])/tag/(program+".z"))["timeline_panel"]
        nodes=[n for n in ET.fromstring(svg).iter()if n.get("data-rv-id")in(call,dot)]
        pos={(n.get("data-hash"),n.get("cx")or n.get("x"),n.get("cy")or n.get("y"))for n in nodes}
        assert len(nodes)==2 and len(pos)==1 and all(next(iter(pos)))
        result.append(dict(pos=pos.pop(),call=x,dot=y))
    return result

def read(f):
    with open(f)as rows:
        yield from map(json.loads,rows)

def receipts(c):
    return {**c,'cites':[{k:v for k,v in ref.items()
            if k not in ('explain','brief','quotes')}for ref in c["cites"]]}

def variant(row,left,right):
    if receipts(left)!=receipts(right):return
    changed=[]
    for a,b in zip(left['cites'],right['cites'],strict=True):
        if a['quotes']==b['quotes']:continue
        old,new=(tuple(' '.join(s)for s in r['quotes'])for r in [a,b])
        key=row['program'],a['id'],old,new
        if len(headings.get(key,[]))==1:
            changed.extend(headings[key])
        else:
            shared=[dict(**x,shared=proof)for (p,dot,o,n),xs in headings.items()
                 if (p,o,n)==(key[0],old,new)and(proof:=overlay(p,a["id"],dot))for x in xs]
            if len(shared)!=1:return
            changed.extend(shared)
    return changed

headings=defaultdict(list)
browser={}
for x in read(sys.argv[2]):
    if x['reason']=='reading':
        browser[x['program'],x['mark']]=x
    if x['reason']=='same full meaning, shifted heading':
        headings[x['program'],x['mark'],tuple(x['old']),tuple(x['new'])].append(x)
stats=Counter()
for row in read(sys.argv[1]):
    if 'claim'in row:
        stats['same link with surrounding changes']+=1
        continue
    matches=[(z,q)for q in row['after']if(z:=variant(row,row['before'][0],q[0]))is not None]
    assert len(matches)==1,(row['program'],row['body'],row['index'],row['before'][0],row['after'])
    headings_used,selected=matches[0]
    assert selected[1]==row["before"][1]
    label=("same standalone on overlaid dot" if any('shared'in x for x in headings_used)
           else "same standalone on this mark" if headings_used else "position only")
    stats[label]+=1
    print(json.dumps(dict(**row,why=label,witnesses=headings_used),ensure_ascii=False))
print(dict(stats),file=sys.stderr)
