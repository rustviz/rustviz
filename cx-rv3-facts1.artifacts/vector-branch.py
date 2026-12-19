"""Check the literal independently of the selected edge. Exercise both text styles."""
from observe_case import rb, Body, base, pointer_targets, sys, only, counts, replace
from rv3_vectors import inspect
root=base/("generated-"+sys.argv[1])
d=rb.Drawing(root,root/'generated/seed97001_001713.rs.z')
b=Body(d,d.bodies[12],list(pointer_targets(d)))
target=only(t for t in b.by_target.values() if t.m.id=='right@L20:dot:static_lend')
inspect(d)
assert not d.issues and d.stats["verified vector reborrow"]==4
assert b.events[7]['bool'] and b.site(7)['span']==[229,233]
assert b.blocks[2]['switch']==[['0',8]] and b.blocks[2]['otherwise']==3
def bad(data,key,v):
    old=data[key]
    try:
        assert old!=v
        data[key]=v
        d.issues.clear()
        inspect(d)
        assert any(x['issue']=='vector reborrow' and x['mark']==target.m.id for x in d.issues),key
        counts['rejected']+=1
    finally:
        data[key]=old
for style in (0,1):
    words=list(target.m.words)
    words[style]=words[style].replace('tests false','tests true')
    bad(d.marks,target.target,replace(target.m,words=words))
bad(only(q for q in b.raw['events'] if q==b.events[7]),'bool',False)
bad(only(q for q in b.raw['events'] if q==b.events[8]),'ordinal',1)
bad(b.site(7),'span',[228,233])
bad(b.blocks[2],'switch',[['0',3]])
bad(b.blocks[2],'otherwise',8)
print(counts)
