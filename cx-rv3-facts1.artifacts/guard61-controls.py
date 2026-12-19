"""Challenge guard starts independently on displayed marks and MIR/HIR."""
from observe_case import rb,only,Path,base,Body,pointer_targets,replace,counts,summary
from rv3_guard_positions import inspect,identity
import sys

v=base/sys.argv[1]

def read(name):
    f=next(v.rglob(name+".rs.z"))
    d=rb.Drawing(v,f)
    inspect(d)
    assert not d.issues,d.issues
    return d

def change(d,index,label,m,issue="guard pattern and lane"):
    old=d.marks[index]
    assert m!=old
    d.marks[index]=m
    try:
        d.issues=[]
        inspect(d)
        assert any(u["issue"]==issue for u in d.issues),(label,old.id)
        counts[label]+=1
    finally:
        d.marks[index]=old
        d.issues=[]

def verify(name,body,view,handle,x,y):
    d=read(name)
    assert d.stats["guard pattern and lane"]>=2
    b=Body(d,d.bodies[body],list(pointer_targets(d)))
    i,j,g,holder=identity(b,view)
    ev=b.events[view]
    l=ev["place"]["local"]
    counts["positive"]+=1
    def deny(target,key,value):
        old=target[key]
        assert old!=value
        try:
            target[key]=value
            assert not identity(b,view),(name,key)
            counts["compiler "+str(key)]+=1
        finally:
            target[key]=old
    for k in ["immutable_ref","guard_ref"]:
        deny(b.v[l],k,False)
    deny(b.v[l],"names",[])
    deny(b.events[i],"kind","Mut { kind: Default }")
    deny(b.events[i],"loan",None)
    deny(b.events[i],"store",{"local":0,"projection":[]})
    deny(b.events[j],"op","Cast")
    deny(b.site(i),"span",[0,1])
    deny(d.hir,"binding",[])
    deny(d.hir,"guard",[])
    lane=f"{g[5]}.{g[6]}"
    key=(b.owner,lane)
    leg=d.legs[key]
    deny(d.legs,key,leg[:-1]+("if",))
    index=only(k for k,m in enumerate(d.marks) if m.id.startswith(handle)
               and ("for "+holder+" prevents reassignment.") in m.words[0])
    m=d.marks[index]
    assert m.lane==lane
    for mark,desc in [
        (replace(m,lane=lane+".1"),"nested arm"),
        (replace(m,lane=f"{g[5]}.{1-g[6]}"),"sibling"),
        (replace(m,lane=""),"erased arm"),
        (replace(m,line=m.line+1,end=m.end+1),"line"),
        (replace(m,end=m.end+1),"extent"),
        (replace(m,endpoints=("0",None)),"axis"),
        (replace(m,binding=None),"binding"),
        (replace(m,column="gone"),"column"),
        (replace(m,hit=None),"unreachable"),
    ]:
        change(d,index,desc,mark)
    for k in [0,1]:
        for old,new,what in [(x,y,"lender"),("for "+holder,"for another","holder"),
                             ("reassignment","storage","permission")]:
            text=list(m.words)
            assert old in text[k],(name,text[k],old)
            text[k]=text[k].replace(old,new)
            change(d,index,what+" "+str(k),replace(m,words=text))

verify("shadow_match_arm",3,34,"opt@L9:dot:","Some part of opt","None part of opt")
verify("match_guard_borrow",4,22,"opt@L6:dot:","Some part of opt","Some part of wrong")
verify("btree_prune_one_child_drop_flag",16,19,"tree@L14:dot:","left in the","right in the")
verify("closure_inside_match_guard_borrows_pattern_binding",3,11,"opt@L4:dot:","String in opt","String in wrong")
verify("list_continue_after_reinit",10,22,"cur@L11:dot:","second field","first field")
verify("box_payload_whole_move_898",4,109,"b2@L19:dot:","*b2","b2")

d=read("p4_arm_identity")
for index,m in enumerate(d.marks):
    if not m.id.startswith("v@b5_p0@L8:dot:"):continue
    assert not m.lane
    counts["positive"]+=1
    for k,w in enumerate(m.words):
        front,sep,tail=w.partition(". ")
        assert "guard" in front and "ends" in tail
        text=list(m.words)
        text[k]=tail+" "+front+"."
        change(d,index,"ends before start "+str(k),replace(m,words=text))

d=read("match_guard_let_chain")
assert d.stats["guard operand lane"]==2
for index,m in enumerate(d.marks):
    if not m.id.startswith(("s@b4_p1@L7:dot:","words@L7:dot:static_lend")):continue
    assert m.lane=="44.1"
    counts["positive"]+=1
    for lane in ["","44.0","44.2"]:
        change(d,index,"condition operand "+lane,replace(m,lane=lane),"guard operand lane")
assert counts["positive"]==9
summary()
