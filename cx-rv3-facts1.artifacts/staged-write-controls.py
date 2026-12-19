"""Keep a staged rhs, its transfer, and any old-value destructor distinct."""
from observe_case import Trial, summary
from rv3_members import members
from rv3_transfers import transfers

a=Trial(members,"arm_join_boundaries_1966",12,34)
assert 31 not in a.claim[0] and a.b.events[31]["k"]=="DropSite"
a.wording("saved","other",1)
a.wording("Some","None",0)
a.wording("binding","another",2)
a.change(34,"move_out",[])
a.change(30,"move_out",[])
a.change(29,"op","Cast")
a.change(33,"op","Cast")
a.detach(0)
a.detach(1)
a.detach(2)

a=Trial(members,"advanced_deref",3,79)
a.wording("immutable","mutable",1)
a.change(70,"kind","Mut { kind: Default }")
a.change(72,"place",{"local":20,"projection":[]})
a.change(77,"op","Use")
a.detach(1)

a=Trial(members,"advanced_deref2",3,10)
a.equivalent(0,"mutable","immutable")
a.wording("mutable","immutable",1)
a.change(5,"kind","Shared")
a.change(7,"kind","Shared")
a.change(10,"move_out",[])
a.detach(1)

a=Trial(members,"alias_d_other",3,9)
a.wording("*second","second",1)
a.change(7,"place",{"local":2,"projection":[]})
a.change(4,"copy_type",False)
a.detach(1)

for i in (16,17):
    a=Trial(transfers,"aggregate_hold_end_1941",4,i)
    a.wording("items[0]","items[1]",0)
    a.change(17,"place",{"local":3,"projection":[{"constant_index":{
        "from_end":False,"min_length":2,"offset":1}}]})
    a.change(17,"place",{"local":3,"projection":[{"constant_index":{
        "from_end":True,"min_length":2,"offset":0}}]})
    a.detach(0)
summary()
