"""Distinguish constructor roles, result slots, parent receipts and names."""
from observe_case import Trial, summary, replace, only
from rv3_returns import returns

a=Trial(returns,"wt1_destructuring_lets",6,3)
a.wording("first field","second field",0)
a.wording("String::from","String::new",0)
a.change(0,"callee","std::string::String::new")
a.change(0,"successor",[0,0])
a.change(3,"ordinal",1)
a.change(3,"move_out",[])
a.change(3,"type","std::string::StringWrapper")
a.change(4,"ordinal",0)
a.detach(0)
marks=a.d.marks
i=a.claim[1][0][0]
m=marks[i]
positions=[j for j,g in enumerate(marks) if g.role==m.role and g.symbols==m.symbols and g.line==m.line]
k=only(j for j in positions if j!=i)
later=marks[k]
a.reject([(marks,i,replace(m,hit=later.hit)),(marks,k,replace(later,hit=m.hit))],"reverse arrow positions")
a.reject([(marks,i,replace(m,words=later.words)),(marks,k,replace(later,words=m.words))],"reverse field text")
a.reject([(marks,i,replace(m,symbols=("String::from","next")))],"wrong end")
fn=next(j for j,g in enumerate(marks) if g.role=="fn" and g.symbols==m.symbols and g.line==m.line)
for key,value in [("hit",None),("words",["String::from","String::new"]),("handle",None),("line",90)]:
    a.reject([(marks,fn,replace(marks[fn],**{key:value}))],"glyph "+key)

a=Trial(returns,"combos/enum_slice_pat_at_rest_move",9,13)
a.wording("second field","third field",2)
a.wording("mid","head",3)
a.change(14,"ordinal",2)
a.change(8,"move_out",[])
a.change(16,"place",dict(local=5,projection=[]))
a.detach(0)
a.detach(3)

a=Trial(returns,"combos/enum_mixed_ref_mut_and_move_fields",9,40)
a.wording("Ping","Pong",0)
marks=a.d.marks
i=a.claim[1][1][0]
for change in [{"handle":"other"},{"column":"unknown"},{"symbols":("↩","caller")}]:
    a.reject([(marks,i,replace(marks[i],**change))],"return glyph "+next(iter(change)))
a.wording("second field","first field",1)
a.change(40,"aggregate",dict(a.b.events[40]["aggregate"],constants=[]))
a.change(41,"ordinal",1)
a.detach(0)
a.detach(1)

a=Trial(returns,"combos/or_pat_slice_pat_partial_array_move",3,13)
a.wording("String","StringWrapper",0)
a.wording("both tests","one test",0)
a.change(12,"aggregate",dict(a.b.events[12]["aggregate"],name="None"))
a.change(13,"type","std::boxed::Box<std::string::String>")
a.change(11,"move_out",[])
a.detach(0)
a.detach(1)

a=Trial(returns,"temporary_let_else_update_matched_field",25,6)
a.wording("element 2","element 1",0)
a.change(6,"ordinal",0)
a.change(6,"move_out",[])
a.detach(0)

a=Trial(returns,"combos/try_op_in_destr_assign_rhs_preserves_old_lhs_on_none",8,86)
a.wording("Some","None",0)
a.wording("first field","second field",0)
a.wording("After two ?","After three ?",2)
a.wording("until","after",1)
a.change(80,"aggregate",dict(a.b.events[80]["aggregate"],kind="array"))
a.change(82,"ordinal",0)
a.change(85,"aggregate",dict(a.b.events[85]["aggregate"],name="Other"))
a.change(86,"move_out",[])
a.detach(1)
a.detach(2)

a=Trial(returns,"destructure_assign_temporary_leftover",7,8)
a.wording("first field","second field",0)
a.wording("field pair","field other",1)
a.change(10,"ordinal",0)
a.change(4,"ordinal",0)
a.change(9,"move_out",[])
a.detach(0)
a.detach(2)

a=Trial(returns,"operator_result_struct_fields",10,18)
a.wording("+","-",0)
a.wording("+","add",0)
a.wording("field label","field samples")
a.change(24,"move_out",[])
a.reject([(a.raw["blocks"][1],"method",False)],"overload")
a.reject([(a.raw["blocks"][1]["arguments"][0],"span",[0,2])],"wrong operand")
a.detach(0)

a=Trial(returns,"rv3_temporary_review",22,6)
a.wording("two is true","two is false",1)
a.wording("Two(…)","One(…)",0)
a.change(6,"aggregate",dict(a.b.events[6]["aggregate"],name="Three"))
a.change(7,"ordinal",1)
a.change(8,"move_out",[])
a.detach(1)

a=Trial(returns,"edition2024/scrutinee_temp_split_chain_1386",3,6)
a.wording("n > 0","n < 0",0)
a.wording("Ok payload","Err payload",0)
a.detach(0)
summary()
