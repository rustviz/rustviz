"""Counterexamples for the origin, edge, recipient and contents of a for binding."""
from observe_case import Trial,summary,counts
from rv3_contact import loop_declarations
from rv3_transfers import transfers

def trial(name,body,i,n):
    a=Trial(transfers,name,body,n)
    assert list(a.claim[0])==[i,n]
    a.detach(0)
    a.change(n,'ordinal',1)
    a.change(n,'op','Cast')
    a.change(n,'copy_type',not a.b.events[n]['copy_type'])
    a.change(n,'type','bool')
    a.change(i,'type','bool')
    p=a.b.events[n]['place']
    a.change(n,'place',dict(local=p['local'],projection=[dict(downcast=0),dict(field=0)]))
    a.change(n,'place',dict(local=p['local'],projection=[dict(downcast=1),dict(field=1)]))
    return a

a=trial("aggregate_iterator_controls_agg7",16,118,119)
a.wording("item after","item before",0)
a.wording("copied","moved",0)
a.wording("immutable","mutable",0)
a.wording("When this iterator yields an item after another ends","When one iterator yields an item and another ends",0)
a.change(109,'successor',[42,0])
a.change(109,'place',dict(local=13,projection=[]))
a.change(115,'input',dict(local=13,projection=[]))
a.change(118,'place',dict(local=18,projection=[]))
a.change(119,'place',dict(local=13,projection=a.b.events[119]['place']['projection']))
for k in [3,16]:
    a.reject([(a.b.blocks[k],"lang",None)],"not IteratorNext")
for k in [4,17]:
    a.reject([(a.b.blocks[k],"switch",[["0",a.b.blocks[k]["switch"][1][1]],["1",a.b.blocks[k]["switch"][0][1]]])],"different switch edge")
a.reject([(a.b.site(115),"lowering",[])],"not for pattern")
a.reject([(a.b.v[37],"ty","std::option::Option<i32>")],"wrong result type")
a.reject([(a.b.v[42],"immutable_ref",False)],"wrong reference")
# No declaration or use tokens in this macro. The bracket must span
# the definition and resolved use inside this loop.
m=a.d.marks[a.claim[1][0][0]]
h=m.handle
def column_check(a,h,key):
    assert loop_declarations(a.d)[h,key.line]==key
    br=next(e for e in a.d.panel.iter() if e.get("data-rv-kind")=="bracket" and e.get("data-hash")==h
            and a.d.physical.get(int(e.get("data-rv-line",0)))==key.line)
    for p in ["data-rv-line","data-rv-line-end","data-hash"]:
        old=br.get(p)
        br.set(p,'99999')
        assert (h,key.line) not in loop_declarations(a.d)
        counts["wrong bracket "+p]+=1
        br.set(p,old)
column_check(a,h,m.binding)
a=trial("deferred_init_loop",3,19,20)
a.wording("next i32","next u32",0)
a=trial("borrow_ends_from_facts_review",4,62,63)
a.wording("mutable reference moved","immutable reference copied",0)
a.change(63,"move_out",[])
a=trial("for_element_move_forms",4,36,37)
a.wording("String moved","String copied",0)
a.change(37,"move_out",[])
m=a.d.marks[a.claim[1][0][0]]
token=a.d.tokens.pop(m.handle)
try:
    assert (m.handle,m.line) not in loop_declarations(a.d)
    counts['indistinguishable columns']+=1
finally:
    a.d.tokens[m.handle]=token
a=trial("shapes/v13_s34_box_dyn_vec",14,71,72)
for i in (71,72):
    a.change(i,'type',a.b.events[i]['type'].replace("Speak","Shape"))
a=trial("shadow_matrix_patterns",6,27,28)
a.wording("y₂ ","y ",0)
m=a.d.marks[a.claim[1][0][0]]
key=m.binding
assert key.local==16 and key.name=="y" and m.column=="y₂"
tokens=a.d.tokens[m.handle]
other,=[h for h,n in a.d.columns.items() if n=="y"]
try:
    a.d.tokens[m.handle]=a.d.tokens[other]
    assert (m.handle,key.line) not in loop_declarations(a.d)
    counts['different y']+=1
finally:
    a.d.tokens[m.handle]=tokens
saved=a.d.tokens[other]
try:
    a.d.tokens[other]=tokens
    assert (m.handle,key.line) not in loop_declarations(a.d)
    counts['duplicate y']+=1
finally:
    a.d.tokens[other]=saved
summary()
