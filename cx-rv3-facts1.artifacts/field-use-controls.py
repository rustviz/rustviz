"""The producer, receiver place, projection and NLL end must all agree."""
from observe_case import Trial, rb, Path, summary, pointer_targets, Body, base, sys
from rv3_field_receivers import fields, inspect
rb.args.generated=Path("scripts/attachment-tests/statics")

a=Trial(fields,"generated/receiver",7,1)
a.wording("cfg","build",0)
a.wording("name field","desc field",0)
a.wording("len borrows","clear borrows",0)
a.wording("immutably","mutably",0)
a.change(0,"successor",[4,0])
a.change(1,"loan",1)
a.change(1,"place",dict(local=3,projection=[dict(field=1)]))
a.change(1,"fields",["desc"])
a.change(2,"op","Use")
a.change(4,"ordinal",0)
a.change(4,"move_out",[])
a.change(5,"successor",[4,0])
a.change(5,"imaginary",True)
a.reject([(a.raw["blocks"][1]["arguments"][0],"span",[0,1])],"wrong receiver")
a.reject([(a.raw["blocks"][1],"method",False)],"non-method")
a.reject([(a.d.hir["field"],0,(*a.d.hir["field"][0][:-1],"desc"))],"other HIR")
a.detach(0)
# A perfect pairing for the two same-site results does not identify
# either individual loan. Keep their ledger entries open.
d=a.d
b=Body(d,d.bodies[7],list(pointer_targets(d)))
fields(b)
assert not b.reasons[17] and not b.reasons[24]
inspect(d)
assert not d.issues and d.stats["temporary field receivers"]==4

a=Trial(fields,"generated/field_methods",8,11)
a.wording("first field","second field",0)
a.wording("field data","field text",0)
a.wording("is_empty","is_ascii",0)
a.change(11,"fields",["0","text"])
a.change(11,"place",dict(local=6,projection=[dict(field=1),dict(field=1)]))
a.change(14,"ordinal",2)
a.change(15,"loan",0)
a.detach(0)

a=Trial(fields,"generated/field_methods",8,27)
a.wording("pop","push",0)
a.wording("mutably","immutably",0)
a.change(27,"kind","Shared")
a.change(27,"fields",["text"])
a.change(0,"at",[10,0])
a.change(0,"place",dict(local=12,projection=[dict(field=0)]))
a.change(0,"loan",2)
a.change(30,"ordinal",2)
a.change(31,"successor",[4,0])
a.reject([(a.raw["loans"][3],"activate",[10,0])],"early activation")
a.detach(0)
summary()
