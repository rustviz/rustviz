"""A local mutation must remove the affected component conclusion."""
from observe_case import Trial, summary, replace
from rv3_components import components

a = Trial(components,"rv3_table_titles_1848",27,30)
a.wording("element 0","element 1",0)
a.wording("field a","field z",0)
a.wording("p in elem","x in elem",0)
a.wording("in elem","in sibling_lent",0)
a.wording("String::new","String::from",0)
a.wording("temporary String","temporary Box",0)
for n in (30,39,46):
    a.change(n,"move_out",[])
    a.change(n,"copy_type",True)
    a.change(n,"ordinal",2)
a.change(27,"successor",[0,0])
a.change(38,"type","Another")
a.reject([(a.b.events[38]["aggregate"],"fields",["z","q","a"])],"different field")
a.reject([(a.raw["blocks"][27]["arguments"][0],"span",[0,1])],"argument position")
arg = next(row for row in a.d.bodies.values() if row["name"]=="elem")["vars"][1]["names"][0]
a.reject([(arg,"name","other")],"argument name")
a.detach(0)
h = a.claim[1][0][0]
marks = a.d.marks
m = marks[h]
j = next(k for k,z in enumerate(marks) if m.line==z.line and z.symbols==m.symbols
         and "element 1" in z.words[0])
other = marks[j]
for prop in ("words","hit"):
    a.reject([(marks,h,replace(m,**{prop:getattr(other,prop)})),
              (marks,j,replace(other,**{prop:getattr(m,prop)}))],"swapped "+prop)
a.reject([(marks,h,replace(m,symbols=("String::from","")))],"caller")
a.reject([(marks,h,replace(m,handle="missing"))],"token")
a.reject([(marks,h,replace(m,endpoints=("??",None)))],"endpoint")
a.reject([(marks,h,replace(m,end=m.line+1))],"extent")

a = Trial(components,"edition2024/if_let_chain_else_try_moved",5,2)
a.wording("Some value","None value")
a.change(2,"ordinal",1)
a.change(5,"move_out",[])
a.reject([(a.b.events[1]["aggregate"],"name","Other")],"variant")
a.detach(0)

a = Trial(components,"p4_iterator_storage",17,34)
a.wording("each Trace","each Vec",0)
a.wording("inner","outer",0)
a.wording("into_iter","iter",0)
a.change(31,"type","Other")
a.change(32,"place",a.b.events[31]["place"])
a.change(33,"type","[Trace; 3]")
a.change(35,"ordinal",0)
a.change(34,"move_out",[])
a.change(41,"move_out",[])
a.reject([(a.b.events[31]["aggregate"],"constants",[])],"constant tuple fields")
a.reject([(a.raw["blocks"][13],"lang",None)],"lang item")
a.detach(0)
summary()
