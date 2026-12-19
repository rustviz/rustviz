"""Independently validate each changed stand-alone phrase and its ordinal.
Run after the delta, HIR inspection, and nll65.py on {"file":program} rows.
"""
import json,os,re,sys,runpy
from pathlib import Path
from collections import Counter
from functools import lru_cache
from observe_case import *
from rv3_or_choices import assertions,agrees,choice
D=runpy.run_path(str(Path(__file__).with_name("order67-mir.py")))
tag=sys.argv[1]
data=sys.argv[2]

@lru_cache(6)
def load(name,owner):
    root=D['D']['locate'](name,tag)
    d=rb.Drawing(base/root.relative_to(base).parts[0],root)
    b=Body(d,d.bodies[owner],list(pointer_targets(d)))
    raw,f=D['fetch'](dict(file=name,body=owner),tag)
    return b,f

def examine(x,p):
    name,owner=x['program'],x['body']
    b,f=load(name,owner)
    at=D['location'](dict(witness=x['occurrence']))
    if p:
        assert p['occurrence']==x['occurrence'] and p['mark']==x['mark']
        assert all(s.startswith(p["old"]) for s in x['old'])
        assert [a.replace(p["old"],p["new"],1) for a in x['old']]==x['new']
        ids=[k for k,e in enumerate(b.events)if tuple(e['at'])==at and e["k"]=="Assignment"]
        i,=ids
        assert agrees(b,i,p["new"]), (name,owner,i,p['new'],b.events[i]['place'],b.site(i),b.v[b.events[i]['place']['local']].get("pattern"))
        c=choice(b,i)
        ids=(c.write,c.read)
    else:
        (t,ids,h),=[(t,ids,h)for t,ids,side,h,pair in assertions(b)if side=="source" and
            [h+s for s in pair]==x["new"] and tuple(b.events[ids[0]]['at'])==at]
        c=choice(b,ids[-1])
        assert c and agrees(b,c.write,h)
        name1=b.root(b.events[ids[0]]['place']['local'])
        assert x['old']==[f"This moves {name1} into a temporary. The assignment to {c.name} uses that value.",
            f"{name1} moves into a temporary for {c.name}."]
    a,z=b.site(c.write)['span']
    code={D['label'](loc):f.code[loc] for k in ids if (loc:=tuple(b.events[k]['at']))}
    assert code[D['label'](tuple(b.events[c.write]['at']))].startswith(f"_{c.local} = "), (name,c,code)
    return dict(x,choice=c.label,events=ids,pattern=b.d.source[c.start:c.stop].decode(),
        dest=c.name,local=c.local,span=[a,z],token=b.d.source[a:z].decode(),mir=code)
r=list(map(json.loads,open(base/(data+'.jsonl'))))
k=lambda x:(x['program'],x['current'])
labels={k(x):x for x in r if x["reason"]=="changed path label"}
conditions={k(x):x for x in r if x["reason"] in ("qualified call","qualified caption")}
seen=set()
items=[]
for x in r:
    if x["reason"]!="different standalone":continue
    if k(x) in conditions:
        p=conditions[k(x)]
        assert all(t.startswith(p["heading"]) for t in x["new"])
        if x["kind"]=="Caption":
            assert p["reason"]=="qualified caption" and k(x) not in labels
        else:
            assert p["reason"]=="qualified call" and p["mir"]
            assert labels.pop(k(x))["new"]==p["heading"]
        seen.add(k(x))
        continue
    if all(t.endswith(" before reassignment.") for t in x["new"]):
        assert x["kind"]=="DirectLimit" and [s[:-1]+" before reassignment." for s in x["old"]]==x["new"]
        continue
    if x["kind"]=="Reserve":
        # The first fragment used to carry the path heading. Verify
        # conservation of both displayed sentences including the end.
        m,=[q for q in r if q["reason"]=="raw tooltip or plan" and q["program"]==x["program"] and q["mark"]==x["mark"]]
        for j,key in enumerate(("data-tooltip-text","data-tooltip-brief")):
            old,new=m["delta"][key]
            h,tail=x["old"][j].split(", ",1)
            assert old.startswith(x["old"][j]) and new.startswith(h+", ")
            assert tail.lower() in new.lower() and x["new"][j].startswith(h+", ")
            for y in r:
                if (y["reason"]=="different standalone" and y["program"]==x["program"]
                        and y["mark"]==x["mark"] and y["kind"]=="DirectLimit"):
                    assert y["old"][j].endswith(".") and y["new"][j]==y["old"][j][:-1]+" before reassignment."
                    assert new.count(y["new"][j])==1
                    new=new.replace(y["new"][j],y["old"][j])
            assert Counter(old.lower().split())==Counter(new.lower().split())
        continue
    assert all(t.startswith("With the ") for t in x["new"]),x
    items.append(x)
c=Counter()
for x in items:
    try:
        q=examine(x,labels.pop(k(x),None))
        print(json.dumps(q,ensure_ascii=False))
        c[q["choice"]]+=1
    except Exception as e:
        c['not checked']+=1
        print(x["program"],x["occurrence"],x['kind'],str(e)[:275],file=sys.stderr)
print(len(items),len(labels),c,file=sys.stderr)
assert items and not labels and not c["not checked"]
assert set(conditions)-seen=={j for j,x in conditions.items() if x.get("kind")=="CopyBehavior"}
