from pathlib import Path
import os,sys,copy
sys.path.insert(0,'scripts')
from rv3_inventory import inventory,immutable_reborrow_end
from rv3_rustc_events import inspect_cache,sentence_units,compare
root=Path(os.getenv('RUNDIR'))/'big'/sys.argv[1]
bodies,_=inspect_cache(root/'aggregate_hold_end_1941.rs.z')
n=0
for b in bodies:
 for r in inventory(b):
    if r["rule"]!="C10":continue
    e=r['raw'];issue=next(t for t in b["events"] if t["k"]=="Borrow" and t["at"]==e["issue"])
    v=b["vars"][e["place"]["local"]]
    def ok(a=e,q=issue,x=v,loans=b["loans"]):
        return immutable_reborrow_end(a,q,x,loans)
    assert ok()
    assert not ok(x={**v,'immutable_ref':False})
    assert not ok(a={**e,'loan':0})
    assert not ok(q={**issue,'loan':0})
    assert not ok(q={**issue,'kind':'Mut { kind: Default }'})
    assert not ok(q={**issue,'at':[999,2]})
    assert not ok(q={**issue,'region':e['region']+1})
    assert not ok(a={**e,'k':'Borrow'})
    assert not ok(loans=b['loans']+[dict(at=e['issue'])])
    for proj in [[],['deref','deref'],[dict(field=0),'deref']]:
        p=dict(local=e['place']['local'],projection=proj)
        assert not ok(a={**e,'place':p},q={**issue,'place':p})
    n+=1
assert n
print('C10',n,'actual ends, 11 controls each')
b,a=inspect_cache(root/'book/c5_07_method_self_consume.rs.z')
j=next(i for i,r in enumerate(a['records']) if r.get('phrase')=='EmptyParameter')
i,k=sentence_units(a)[j];assert k==j
def gaps(q,hold=()):
    return [r['index']for r in compare(b,q,hold)[0] if r['raw']['k']=='DropSite' and not (r['stated']or r.get('steps')or r['rule'])]
assert not gaps(a)
for q in i,j:
 assert 3 in gaps(a,[q])
def alter(q,k,v):
    m=copy.deepcopy(a);r=m['records'][q]
    if k.startswith('fact.'):r=r['fact'];k=k[5:]
    r[k]=v
    assert 3 in gaps(m),(q,k)
for q,k,v in [(i,'mark','xx'),(j,'body',12),(i,'fact.parameter',False),(i,'fact.place',{}),(j,'fact.subject',{}),
 (j,'arm','wrong'),(j,'brief_range',[42,44]),(i,'range',[1,3]),(i,'explain',''),(j,'brief','Still drops.'),
 (j,'fact.checked',False),(j,'fact.boxed',True),(j,'drop_regions',[1])]:alter(q,k,v)
print('parameter end 1 actual pair, 2 withholding tests, 13 controls')
