"""Account for EVERY difference from worker receipts recorded on CP64/65.
Run after the unchanged generic comparator. Check offsets by reading
the corresponding hit with each release (reports, never credits).
"""
import os,json,gzip,sys
from pathlib import Path
from collections import Counter
R=Path(os.environ['RUNDIR'])
I=R/'inbox'
B=R/'big'
def table(dest):
 out={}
 for a in map(json.loads,gzip.open(dest)):
    event=a['event']
    key=a['program'],event['body'],event['index']
    links=event.pop('links')
    assert len(links)==len(set(links))==len(a["claims"])
    out[key]=a
 return out
def dif(l,r,p=''):
 if type(l)!=type(r):yield p,l,r
 elif isinstance(l,dict):
  for k in sorted(set(l)|set(r)):yield from dif(l.get(k),r.get(k),p+'/'+k)
 elif isinstance(l,list)and len(l)==len(r):
  for k,(a,b)in enumerate(zip(l,r)):yield from dif(a,b,p+'/'+str(k))
 elif l!=r:yield p,l,r
def union():
 out={}
 for g,r in [('links-',range(114,120)),('links2-',range(44,50))]:
  for i in r:
   key=g+str(i)
   rows=table(I/key/'evidence.jsonl.gz')
   for k in rows:
    assert k not in out
    out[k]=(key,rows[k])
 return out
obs=table(B/(sys.argv[1]+'-evidence.jsonl.gz'))
base=union()

from observe_case import rb,Body,pointer_targets
from functools import lru_cache
import re

@lru_cache(maxsize=128)
def drawing(tag,program,owner):
    viewer=rb.viewer
    if tag=="v64b":
        rb.viewer=rb.digest((B/"v64b-view/rustviz-lib/src/helpers.js").read_bytes())
    try:d=rb.Drawing(B/tag,B/tag/(program+".z"))
    finally:rb.viewer=viewer
    return Body(d,d.bodies[owner],list(pointer_targets(d)))

def reread(x,tag):
    b=drawing(tag,x['program'],x['event']['body'])
    seen=[]
    for claim in x["claims"]:
        for cite in claim['cites']:
            t=b.by_target[cite['target']]
            assert t.m.id==cite['id'] and t.m.hit==cite['hit']
            for s,field in enumerate(["explain","brief"]):
                i,n=cite[field]
                text=[cue+stmt for cue,stmt in t.words[s][i:i+n]]
                assert text==cite['quotes'][s],(tag,x['program'],i,text,cite['quotes'][s])
            seen.append(t.m.words)
    return seen

assert obs.keys()==base.keys()
counts=Counter()
for k,x in obs.items():
    g,y=base[k]
    if x==y:
        counts["identical worker evidence"]+=1
        continue
    changes=list(dif(y,x))
    if g=="links-116":
        assert k[0]=="rv3_iterator_item_1972.rs"
        assert len(changes)==2
        for path,a,b in changes:
            assert re.fullmatch(r"/claims/0/cites/0/quotes/[01]/0",path)
            assert "the loop runs" in a and a.replace("the loop runs","the loop on L26 runs")==b
        reason="CP65 previous exhausted loop identified"
    elif g=="links-117":
        assert k[0]in("checked_only_join_1929.rs","lf2_closure_never_returns.rs")
        assert len(changes)==16 and all(re.fullmatch(r"/claims/0/cites/[0-7]/(brief|explain)/0",path)
                                        for path,_,_ in changes)
        reason="CP65 order, same exact quotes"
    elif g=="links-118":
        assert k[0]=="call_arg_before_try_1195.rs"
        assert changes==[('/claims/0/cites/1/brief/0',1,5),('/claims/0/cites/1/explain/0',1,4)]
        reason="CP66 success between launch and failure"
    else:raise AssertionError((g,k,changes))
    old=reread(y,"v64b")
    new=reread(x,sys.argv[2])
    counts[reason]+=1
    print(json.dumps(dict(worker=g,key=k,why=reason,changes=changes,old=old,new=new),ensure_ascii=False))
print(dict(counts),file=sys.stderr)
