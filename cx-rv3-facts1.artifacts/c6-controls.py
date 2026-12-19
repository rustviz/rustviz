"""Verify real edges and withhold attribution under targeted changes.
Tests include student work adjacent to a diverging panic in the same block.
"""
from observe_case import *
from rv3_inventory import check_failures, failure_edge, loc
from copy import deepcopy
root=base/sys.argv[1]
def body(name,key):
    d=rb.Drawing(root,root/(name+'.rs.z'))
    return Body(d,d.bodies[key],list(pointer_targets(d)))
def prove(b,n,ok=True):
    r=b.rows[n]
    assert (r["rule"]=="C6")==ok,(b.d.name,b.body,n,r)
    counts["positive" if ok else "retained"]+=1
    if ok:
        assert r["lane"]=="normal" and "failure edge" in r["detail"]
        print(b.d.name,b.body,n,r["raw"]["k"],r["detail"])
def reject(container,key,bad,j=28):
    old=container[key]
    r=b.rows[j]
    assert bad!=old
    assert r["rule"]=="C6"
    undo=r.copy()
    try:
        r.update(rule=None,detail=None)
        container[key]=bad
        check_failures(b)
        assert r["rule"] is None,(key,bad,r)
        counts["rejected"]+=1
    finally:
        container[key]=old
        r.update(undo)

b=body("book/c15_03_ref_deref",3)
assert b.blocks[2]["end"]==[2,18] and b.blocks[2]['targets']==[[5,0]]
for n,l,kind in [(28,1,'LoanEnd'),(29,2,'ReferenceBranch')]:
    e=b.events[n]
    assert e['k']==kind and e['place']==dict(local=l,projection=[]) and e['at']==[0,27]
    assert e['successor']==[2,0] and b.rows[n]['line']==4
    prove(b,n)
assert b.events[25]['successor']==[1,0]
prove(b,25,False)
for key,bad in [
    ("callee","mine::assert_failed"),("failure_macro","other"),
    ("failure_macro","assert_macro"),("failure_macro","assert_ne_macro"),
    ("failure_macro","unreachable_macro"),("panic_target","Panic"),
    ("panic_target","Unknown"),("panic",True),("cleanup",True),
    ("real",False),("targets",[[3,0]]),("checked_targets",[[3,0]])
]:
    reject(b.blocks[2],key,bad)
for i,x in [(2,[[2,0]]),(2,[[3,0]]),(0,[[1,0]])]:
    reject(b.blocks,i,dict(b.blocks[i],targets=x,checked_targets=x))
for key,bad in [
    ("otherwise",2),("switch",[["1",2]]),("invalid",[2]),
    ("tested",dict(local=9,projection=[])),("checked_targets",[[1,0]]),
    ("targets",[[1,0]]),("real",False),("cleanup",True)
]:
    reject(b.blocks[0],key,bad)
for key,bad in [
    ('successor',[1,0]),('successor',[4,0]),('successor',[2,1]),('successor',None),
    ('at',[0,26]),('k','Borrow'),('imaginary',True)
]:
    reject(b.events[28],key,bad)
reject(b.events[24],"ordinal",1)
reject(b.events[24],"op","Use")
reject(b.v[10],"ty","i32")
reject(b.site(28),"macros",[["different","assert_eq"]])
reject(b.site(28),"callsite",[0,1])
reject(b.sites["bb2[18]"],"macros",[])
reject(b.raw,"cleanup_keeps",[[0,[0,1]]])
reject(b.raw,"cleanup_keeps",[[1,[0,27]]],29)
reject(b.rows[28],"lane","cleanup")
reject(b.rows[28],"lane","unreachable")
b=body("assert_macro_args_817",3)
for i in (20,56,117,167,210):
    prove(b,i)
reject(b.site(20),"callsite",[0,1],20)
assert "debug_assert_ne_macro" in failure_edge(b,24,25)
b=body("alias_d_other",5)
prove(b,75)
b=body("combos/enum_method_downgrade_keeps_mut_borrow",10)
assert b.blocks[9]['invalid']==[10] and b.blocks[9]['switch']==[['0',11],['1',12]]
for n in [24,25]:
    prove(b,n)
reject(b.events[22],"op","Use",24)
reject(b.sites["bb12[0]"],"macros",[],24)
reject(b.blocks[12],"failure_macro","assert_macro",24)
reject(b.blocks[12],"panic",False,24)
reject(b.d.legs,only(x for x,leg in b.d.legs.items() if x[0]==10 and leg[:2]==(429,443)),
       (417,443,*only(leg for x,leg in b.d.legs.items() if x[0]==10 and leg[:2]==(429,443))[2:]),24)
b=body("exit_borrowed_owner_panic",3)
for i in (16,17,18,20):
    prove(b,i,False)
assert b.events[18]['k']=='Borrow' and b.events[18]['place']['local']==9 and b.rows[18]['line']==8
for name,key,ln in [
    ("let_copy_assigned_after_return_930",4,20),
    ("let_else_exit_drops_906",7,23),
    ("match_binding_end_in_nested_arm_1513",5,32),
    ("unwind_paths_1884",8,29),
    ("shapes/cr_p28_assert_leg",3,8)
]:
    b=body(name,key)
    kept=[r for r in b.rows if r['line']==ln and r["lane"]=="normal"]
    assert kept and any(not r["rule"] for r in kept) and not any(r["rule"]=="C6" for r in kept),name
    counts['written line retained']+=1
print(counts)
