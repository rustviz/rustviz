"""Keep a nested field, its root and its supplying operand inseparable."""
from observe_case import Trial,summary,replace
from rv3_members import members
from rv3_transfers import transfers
from rv3_destruction import drops

def path(t,idx=0,key=(0,0)):
    slot=t.d.marks[t.claim[1][idx][0]].binding
    names=t.d.members[slot]
    t.reject([(names,key,"other."+names[key].split(".")[-1])],"wrong parent")
    t.reject([(names,key[:-1],"other")],"wrong prefix")
    t.reject([(names,key,names[key]+".other")],"wrong depth")
    t.reject([(names,key,names[key].split(".")[0]+".other")],"wrong leaf")

name="struct_partial_move_nested"
t=Trial(members,name,9,0)
path(t)
t.wording("o.inner.x","o.inner.y",0)
t.wording("String::from","String::new",0)
t.detach(0)
t.change(0,"type","Another")
t.change(0,"successor",[0,0])
t.change(3,"ordinal",1)
t.change(3,"move_out",[])
t.change(3,"place",dict(local=4,projection=[]))
t.reject([(t.b.events[2]["aggregate"],"fields",["y","x"])],"field order")
t.reject([(t.b.events[8]["aggregate"],"fields",["z","inner"])],"outer order")

t=Trial(members,name,9,2)
path(t,1,(0,1))
t.change(2,"type","Out")
t.change(9,"ordinal",1)
t.wording("o.inner.y","o.inner.x",1)
t.wording("an In","an Out",2)
for i in range(3):
    t.detach(i)

t=Trial(transfers,name,9,14)
path(t,1)
t.wording("o.inner.x","o.inner.y")
t.change(14,"place",dict(local=1,projection=[dict(field=0),dict(field=1)]))
t.change(14,"move_out",[])
t.detach(0)
t.detach(1)

t=Trial(members,"aggregate_hold_end_1941",12,20)
path(t,1,(1,0))
t.wording("nested.1.0","nested.0.1")
t.change(20,"place",dict(local=2,projection=[]))
t.change(20,"kind","Mut { kind: Default }")
t.change(20,"store",dict(local=9,projection=[]))
t.change(23,"ordinal",1)
t.change(23,"type","&'a mut std::string::String")
t.reject([(t.raw["vars"][10],"immutable_ref",False)],"borrower kind")
t.equivalent(0,"nested.1.0","nested.1.1")
# This borrow is visible on both the arrow and the source dot. Corrupt
# either one after disabling the other and require that it fails alone.
marks=t.d.marks
first=t.claim[1][0][0]
same={i:m for i,m in enumerate(marks) if m.line==marks[first].line and m.hit and m.words==marks[first].words}
assert {m.role for m in same.values()}=={"dot","arrow"}
for j,m in same.items():
    try:
        for k,a in same.items():
            if j!=k:
                marks[k]=replace(a,hit=None)
        t.claim[1][0]=(j,*t.claim[1][0][1:])
        t.detach(0)
    finally:
        for k,a in same.items():
            marks[k]=a
t.claim[1][0]=(first,*t.claim[1][0][1:])
t.detach(1)

t=Trial(drops,"known_bugs/1728_struct_nested_maybe_moves",9,18)
path(t)
t.wording("p.i.a","p.i.b")
t.wording("p.z","p.i.z")
for j,fields in ((25,(0,1)),(28,(1,))):
    drop,=[e for e in t.raw["runtime"] if dict(e,k="RuntimeDrop")==t.b.events[j]]
    t.reject([(drop,"place",dict(local=1,projection=[dict(field=i) for i in fields]))],"drop place")
    t.reject([(drop,"fields",["i","wrong"])],"drop spelling")
t.detach(0)
summary()
