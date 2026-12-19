"""Withhold a static-access credit after changes to raw rustc,
physical evidence or either style. Do not load the product's proof."""
from observe_case import *
from rv3_static_access import accesses

rb.args.generated = Path("scripts/attachment-tests/statics")
def trial(name,owner,j):
    return Trial(accesses,"generated/"+name,owner,j)

a=trial("update",6,8)
a.wording("COUNT","WORDS")
a.change(7,"static_address",4)
a.change(7,"constant",False)
a.change(8,"place",dict(local=4,projection=[]))
a.reject([(a.raw["vars"][4],"item_body",4)],"different item")
a.reject([(a.raw["vars"][4],"thread_local",True)],"thread-local address")
a.reject([(a.d.bodies[3]["static_item"],"mutable",False)],"immutable item")
a.detach(0)

a=trial("update",7,11)
a.wording("len","iter")
a.wording("immutably","mutably")
a.wording("WORDS","COUNT")
a.change(10,"static_address",3)
a.change(11,"place",dict(local=8,projection=[]))
a.change(11,"store",dict(local=6,projection=[]))
a.change(15,"unsize_ref",False)
a.change(18,"ordinal",0)
a.change(17,"callee","core::slice::<impl [T]>::is_empty")
a.reject([(a.raw["blocks"][2],"method",False),
          (a.raw["blocks"][2],"callee","core::slice::<impl [T]>::is_empty")],"other method")
a.detach(0)

a=trial("paths",6,15)
a.wording("flag is true","flag is false")
a.wording("When flag is true, ","")
a.wording("SCORE","PRIMES")
a.detach(0)

a=trial("paths",6,19)
a.wording("else branch","if branch")
a.detach(0)

a=trial("fields",8,4)
a.wording("TEXT.name","TEXT.value")
a.change(4,"fields",["value"])
a.change(4,"place",dict(local=a.b.events[4]['place']['local'],projection=["deref",{"field":1}]))
a.detach(0)

a=trial("shadow",7,3)
a.wording("two::ITEM","one::ITEM")
a.change(2,"static_address",4)
a.detach(0)

a=trial("same_line",6,19)
a.wording("Another","The first")
a.change(17,"place",dict(local=7,projection=[]))
a.detach(0)

a=trial("stores",5,5)
a.wording("LOG","OTHER")
a.wording("from v","from w")
a.wording("dropped","kept")
a.change(4,"normal",[2,0])
a.change(4,"replace",False)
run=only(x for x in a.raw["runtime"] if x["runtime"]==[0,4] and x["at"]==[0,4])
a.reject([(run,"glue",False)],"no runtime destructor")
a.reject([(run,"place",dict(local=8,projection=["deref"]))],"different runtime place")
a.change(2,"copy_type",True)
a.change(6,"place",dict(local=0,projection=[]))
a.detach(0)
summary()
