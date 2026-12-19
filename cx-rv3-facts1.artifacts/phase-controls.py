"""Distinguish a reborrow from a copy, and a tested literal from unrelated literals."""
from observe_case import Trial, summary, replace
from rv3_receivers import receivers
from rv3_borrows import borrows
import sys

a=Trial(receivers,"rv3_m0_value_identity",10,104)
a.wording("In the else branch","In the then arm",0)
a.wording("Iter iterator","Chars iterator",0)
a.change(110,"kind","Mut { kind: Default }")
a.change(110,"store",dict(local=8,projection=[]))
a.change(115,"op","Use")
a.change(107,"successor",[27,0])
a.change(108,"ordinal",0)
a.detach(0)

a=Trial(receivers,"generated/seed97001_001439",19,111,tag="generated-"+sys.argv[1])
a.wording("Boolean constant tests true","Boolean constant tests false",0)
a.wording("IterMut iterator","Iter iterator",0)
a.change(83,"bool",False)
a.change(83,"constant",False)
a.change(84,"ordinal",1)
a.reject([(a.raw["blocks"][22],"tested",dict(local=43,projection=[]))],"different Boolean constant")
a.detach(0)

a=Trial(borrows,"field_compound_assign_through_ref",6,27)
a.wording("add_assign","sub_assign")
a.wording("until","after")
a.change(0,"place",dict(local=1,projection=["deref"]))
a.change(15,"kind","Shared")
a.change(16,"op","Cast")
a.change(25,"ordinal",0)
a.change(27,"imaginary",True)
a.change(27,"successor",[3,0])
a.reject([(a.raw["blocks"][1],"method",False)],"not an operator")
a.reject([(a.raw["blocks"][1]["arguments"][1],"span",[0,2])],"different right side")
a.equivalent(0,"until","after")
marks=a.d.marks
same=[(j,m) for j,m in enumerate(marks) if m.words==marks[a.claim[1][0][0]].words and m.hit]
assert len(same)==2
for key,value in (("lane","99999.1"),("line",99999),("hit",None),("column","different")):
    a.reject([(marks,j,replace(m,**{key:value})) for j,m in same],key)
for key,value in (("body",-1),("local",0)):
    a.reject([(marks,j,replace(m,binding=replace(m.binding,**{key:value})))for j,m in same],key)
summary()
