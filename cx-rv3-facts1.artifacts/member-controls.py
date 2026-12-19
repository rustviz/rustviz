"""Try to substantiate the same product operations after detaching evidence."""
from observe_case import Trial, summary, replace
from rv3_members import members

case="aggregate_hold_end_1941"

a = Trial(members,case,11,18)
a.wording("record.first","record.second",1)
a.wording("immutable","mutable",1)
a.change(18,"ordinal",1)
a.change(4,"kind","Mut { kind: Default }")
a.change(6,"place",{"local":5,"projection":[]})
a.detach(1)

a = Trial(members,case,12,25)
a.wording("nested.0[0]","nested.0[1]")
a.wording("nested.0[1]","nested.0[2]")
a.change(25,"ordinal",1)
a.change(19,"ordinal",0)
a.detach(-1)

a = Trial(members,case,16,3)
a.wording("data[0]","data[1]")
a.wording("String::from","String::new")
a.change(0,"callee","different::from")
a.change(0,"successor",[0,0])
a.change(3,"move_out",[])
a.change(3,"ordinal",1)
a.detach(0)

a = Trial(members,case,21,34)
a.wording("immutable reborrow","mutable reborrow",1)
a.wording("*source","source",0)
a.detach(0)

a = Trial(members,"aggregate_operand_loans_1657",17,12)
a.wording("M payload","S payload",1)
a.wording("flag is true","flag is false",0)
idx=a.claim[1][0][0]
m=a.d.marks[idx]
for style,old,new in [(0,"mutably","immutably"),(1,"Mutable","Immutable")]:
    words=list(m.words)
    assert old in words[style]
    words[style]=words[style].replace(old,new)
    a.reject([(a.d.marks,idx,replace(m,words=words))],"wording "+str(style))
a.change(0,"loan",0)
a.change(8,"kind","Shared")
a.detach(0)
a.detach(1)

a = Trial(members,"aggregate_operand_loans_1657",24,11)
a.wording("second","first",1)
a.wording("*r","r",1)
a.wording("L86","L85",1)
a.change(11,"ordinal",0)
a.change(7,"copy_type",False)
a.detach(1)

a = Trial(members,"arm_local_lender_outer_holder_1498",5,5)
a.wording("tp.0","tp.1",1)
a.wording("Copy","Clone",2)
a.change(3,"move_out",[])
a.detach(2)

a = Trial(members,"array_elem_mut_ref_1319",4,8)
a.wording("k[0]","k[2]",0)
a.change(8,"move_out",[])
a.detach(2)

a = Trial(members,"adapter_loops_on_mut_1066",14,23)
a.wording("vec!","format!",0)
a.change(23,"ordinal",1)
a.detach(0)

summary()
