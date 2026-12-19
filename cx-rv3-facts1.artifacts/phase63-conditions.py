"""Actual call reservation, activation and caller-use rules under widened
MIR switch spans. Keep the switch itself, not a neighboring source test."""
from observe_case import *
from rv3_borrows import borrows
from rv3_boundaries import boundaries
from rv3_inventory import loc
from rv3_receiver_order import through_result
from rv3_paths import outcomes, selected_boolean

for name,body,n,rule,cue,wrong in [
    ("branch_legs_table_review_1866",6,6,borrows,"When c is false","When c is true"),
    ("known_bugs/1677_drop_holder_rhs",10,76,boundaries,"When c is true","When c is false"),
    ("shapes/str8_match_arm_after_continuation",5,23,borrows,"When flag is true","When flag is false"),
    ("edition2024/chain_assigns_mut_ref_603",3,29,borrows,"r.len() > 3","r.len() > 4"),
    ("edition2024/fubatch2_chain_moves_mut_ref_1068",3,35,borrows,"r.len() > 3","r.len() < 3"),
]:
    t=Trial(rule,name,body,n)
    b=t.b
    m=b.by_target[t.claim[1][0][0]].m
    t.wording(cue,wrong)
    for attr,val in (("hit",None),("line",9999),("lane","876.0"),("column","other"),
                     ("binding",replace(m.binding,local=0))):
        edits=[(t.d.marks,i,replace(p,**{attr:val})) for i,p in enumerate(t.d.marks)
               if p.line==m.line and p.handle==m.handle and p.role in ("dot","call")]
        t.reject(edits,attr)
    k=b.events[n]["at"][0]
    selected=only(v for v in outcomes(b,k) if v[0]=="bool")
    assert selected and selected_boolean(b,n,cue.removeprefix("When "),selected)
    _,answer,where,to,_=selected
    bb=b.blocks[where]
    switch=bb["end"]
    operand=bb["tested"]
    i=only(b.peers(switch,("Move","Copy"),operand))
    a,z=b.site(i)["span"]
    print(name,n,selected,operand,switch,b.source(i,"span"))
    t.reject([(bb,"switch",[])],"no switch")
    t.reject([(bb,"tested",dict(local=0,projection=[]))],"switch operand")
    t.reject([(b.site(i),"macros",[[2,"other"]])],"generated")
    t.reject([(b.site(i),"callsite",[1,2])],"foreign callsite")
    t.change(i,"ordinal",2)
    t.change(i,"type","usize")
    t.change(i,"op","Call")
    if b.events[i]["k"]=="Copy":
        alias,=b.v[operand["local"]]["names"]
        use=only(u for u in t.d.hir["use"] if u[4]==b.owner and a<=u[0]<u[1]<=z)
        t.reject([(t.d.hir,"use",[u for u in t.d.hir["use"] if u!=use])],"definition resolution")
        t.reject([(t.d.hir,"leg",[q for q in t.d.hir["leg"] if q[7]!=a])],"match start")
        t.change(i,"copy_type",False)
        t.reject([(b.v[operand["local"]],"ty","u8")],"wrong Boolean local")
        t.reject([(alias,"name","other")],"wrong variable")
        t.reject([(alias["source"],"span",[0,1])],"different alias")
        t.reject([(b.v[operand["local"]],"guard_ref",True)],"guard")
    else:
        j=b.definition(i)
        op=b.events[j]
        x,y=b.site(j)["span"]
        print("tail",op["at"],op["operator"],op["usize"],b.source(j,"span"))
        t.wording("matching Some","matching None")
        t.reject([(t.d.hir,"block",[u for u in t.d.hir["block"] if u[:2]!=(a,z)])],"block extent")
        t.reject([(t.d.hir,"tail",[u for u in t.d.hir["tail"] if u[:2]!=(x,y)])],"tail extent")
        t.reject([(t.d.hir,"operation",[u for u in t.d.hir["operation"] if u[:2]!=(x,y)])],"operator HIR")
        t.reject([(b.site(j),"span",[x,y-1])],"operator span")
        t.change(j,"operator","Le")
        t.change(j,"usize",4)
        t.change(j,"type","u32")
        lhs=only(b.peers(op["at"],("Copy","Move")))
        t.change(lhs,"ordinal",1)
        t.change(lhs,"type","i32")
        t.change(b.definition(lhs),"successor",[0,0])

t=Trial(through_result,"edition2024/progen_1906_1127_45_sibling_holder",3,35)
b=t.b
t.detach(0)
for word in ("both tests match None","the call needs","requires mut on","as_mut","the mutable borrow of o ends"):
    t.wording(word,"wrong")
t.change(35,"kind","Shared")
t.change(38,"ordinal",2)
t.change(37,"successor",[0,0])
t.change(91,"successor",[13,3])
t.change(91,"loan",0)
t.reject([(b.raw["loans"][2],"activate",[8,1])],"activation")
t.reject([(b.raw["indexed"],str(b.events[35]["region"]),"")],"region")
summary()
