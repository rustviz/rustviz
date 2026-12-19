"""Falsify the independent reader's vector premises, never the witnesses."""
from observe_case import rb, Body, base, pointer_targets, sys, only, counts
from rv3_vectors import inspect
root=base/sys.argv[1]

def case(name,key,mark):
    global d,b,target
    target=mark
    d=rb.Drawing(root,root/(name+'.rs.z'))
    b=Body(d,d.bodies[key],list(pointer_targets(d)))
    d.departures={}
    inspect(d)
    assert not d.issues and d.stats["verified vector reborrow"],(name,d.issues)
    counts["positive"]+=1

def reject(data,key,bad):
    old=data[key]
    try:
        assert old!=bad,(key,old)
        data[key]=bad
        d.departures={}
        d.issues.clear()
        inspect(d)
        check={x["style"] for x in d.issues if x["issue"]=="vector reborrow" and x["mark"]==target}
        assert check=={0,1}, (target,key,bad,check,d.issues[:1])
        counts["rejected"]+=1
        print("rejected",target,key,str(bad))
    finally:
        data[key]=old

def event(i,key,value):
    raw=only(q for q in b.raw["events"] if q==b.events[i])
    assert raw is not None,(target,i)
    reject(raw,key,value)

case("approx_element_ref_689",3,"x@L8:dot:mutable_lend")
event(1,"callee","Box::<T>::new")
event(2,"loan",1)
event(2,"kind","Shared")
event(2,"store",dict(local=5,projection=[]))
event(3,"type","&i32")
event(3,"op","Use")
event(4,"place",dict(local=6,projection=[]))
event(4,"loan",0)
event(4,"region",b.events[2]["region"])
event(4,"store",dict(local=6,projection=[]))
event(5,"op","Use")
event(6,"place",dict(local=4,projection=["deref",dict(field=0),dict(field=1),dict(field=0)]))
event(6,"type","[&mut i32; 2]")
event(7,"ordinal",1)
event(7,"move_out",[])
event(7,"copy_type",True)
event(7,"place",dict(local=6,projection=[]))
event(8,"op","Cast")
event(9,"move_out",[])
event(9,"place",dict(local=3,projection=[]))
event(13,"type","std::vec::Vec<&i32>")
event(13,"callee","other::box_assume_init_into_vec_unsafe")
event(14,"ordinal",0)
event(14,"move_out",[])
reject(b.raw["loans"][1],"store",dict(local=6,projection=[]))
reject(b.site(2),"span",[0,1])
reject(b.site(4),"callsite",[0,1])
reject(b.site(6),"macros",[["unrelated","vec"]])
reject(b.site(13),"macros",[["unrelated","vec"]])
for tag in ["member_expr","product_expr","use"]:
    reject(d.hir,tag,[])
case("read_through_element_ref",6,"a@L16:dot:static_lend")
event(33,"aggregate",dict(b.events[33]["aggregate"],fields=["q"]))
event(34,"ordinal",1)
event(34,"move_out",[])
event(34,"copy_type",False)
event(36,"type","Other<'?80>")
reject(d.hir,"member_expr",[r for r in d.hir["member_expr"] if r[6]!="r"])
case("return_nested_place",33,"ps@b33_p2@L79:dot:static_lend+static_reacquire")
event(408,"loan",0)
event(410,"callee","other::Index::index")
event(413,"place",dict(local=74,projection=[]))
event(419,"place",dict(local=74,projection=["deref"]))
reject(d.hir,"address",[])
print(counts)
