"""Exercise plain XML text, tails and the non-expanded let-mut pattern.
No plugin labels, variable-name substrings or line guesses locate a use.
"""
from observe_case import *
from read import ET
from rv3_bound_dots import rows as supports
from rv3_passes import loop_call,events
from copy import deepcopy
import re,sys
root=base/sys.argv[1]
c=Counter()

def panel(source,content):
    node=ET.fromstring('<g><text data-rv-kind="code_line" data-rv-line="1">'
         '<tspan class="line-number">1 </tspan>'+content+'</text></g>')
    return rb.rows(node,source.encode())[1]

def linked(word, h="e"):
    return f'<tspan data-hash="{h}">'+word+'</tspan>'

for lead in ('Some(', '<tspan>Some</tspan>(', '<tspan>So</tspan>me('):
    for suffix in ('',' // rustviz: skip',' // rustviz: hide'):
        src="let λ = Some(e);"+suffix
        drawing="let λ = "+lead+linked("e")+");"
        found=panel(src,drawing)
        i=len("let λ = Some(".encode())
        assert found=={"e":{(i,i+1)}},found
        c["tail and prefix"]+=1
        for old,new in [("let","met"),("(", "{ "),(")","]"),(";",""),("λ","x")]:
            assert not panel(src,drawing.replace(old,new)),(old,new)
            c["wrong row"]+=1
fn='<tspan class="fn" hash="1">call</tspan>('+linked("e")+')'
assert panel("::call(e)",fn)=={"1":{(2,6)},"e":{(7,8)}}
c["function prefix"]+=1
for source,raw in [("::call(e)",fn.replace('class="fn"','class="other"')),("::call(e)",linked("call")+"("+linked("e")+")"),
                   ("::call(q)",fn),("call(e) // other",fn),("::other(e)",fn),("::call(e)",fn.replace("call","odd"))]:
    assert not panel(source,raw),(source,raw)
    c["incorrect prefix"]+=1

def load(file):
    return rb.Drawing(root, root/(file+".rs.z"))

# The isolated e in Some(e), as distinct from the end of Some.
d=load("same_name_bindings_1400")
for line in (9,13):
    a,z=d.offs[line-1:line+1]
    raw=d.source[a:z]
    pos=raw.index(b"Some(e)")+a
    pairs=set().union(*d.tokens.values())
    assert (pos+5,pos+6) in pairs and (pos+3,pos+4) not in pairs,line
    assert any(h[:2]==(pos+5,pos+6) and h[-1]=="e" for h in d.hir["definition"])
    c["correct e"]+=1

# Every identified simple let-mut among I57's new positives.
for name in ("nfix1_mixed_mut_header","nfix1_neon_p11_shadow_mut",
             "p4_write_loan","p4_box_join","identity_by_mir_local"):
    d=load(name)
    keys={k for k in supports(d).values() if d.source[k.start-4:k.start]==b"mut "}
    assert keys,name
    for k in sorted(keys,key=lambda k:k.start):
        def test(label,mutate):
            alt=deepcopy(d)
            info=alt.bodies[k.body]["vars"][k.local]
            alias=info["names"][0]["source"]
            pat=info["pattern"]
            mutate(alt,info,alias,pat)
            assert k not in supports(alt).values(),(name,k,label)
            c[label]+=1
        c["mut positive"]+=1
        test("foreign pattern",lambda d,v,a,p:p.update(span=[k.start-1,k.stop],callsite=[k.start-1,k.stop]))
        test("changed start",lambda d,v,a,p:a.update(span=[k.start-3,k.stop],callsite=[k.start-3,k.stop]))
        test("changed stop",lambda d,v,a,p:a.update(span=[k.start-4,k.stop+1],callsite=[k.start-4,k.stop+1]))
        test("lowered",lambda d,v,a,p:p.update(lowering=["for"]))
        test("lowered name",lambda d,v,a,p:a.update(lowering=["for"]))
        test("expanded",lambda d,v,a,p:p.update(macros=["vec!"]))
        test("expanded name",lambda d,v,a,p:a.update(macros=["vec!"]))
        test("argument",lambda d,v,a,p:v.update(arg=True))
        test("temporary",lambda d,v,a,p:v.update(user=False))
        test("source",lambda d,v,a,p:setattr(d,"source",d.source[:k.start-4]+b"ref "+d.source[k.start:]))
        for table in ("editable","let"):
            test("missing "+table,lambda d,v,a,p:d.hir.update({table:[]}))
            test("duplicate "+table,lambda d,v,a,p:d.hir.update({table:d.hir[table]*2}))

d=load("loop_var_name_reuse")
b=Body(d,d.bodies[3],list(pointer_targets(d)))
m=only(t.m for t in b.participants[122]if t.m.role=="call"and t.m.line==27)
if m is None:m=only(m for m in d.marks if m.role=="call"and m.line==27 and m.column=="y")
p="When the loop on L26 gets an item, "
assert loop_call(b,m,p)==443
assert list(events(b,m,"Borrow",p))==[443] and list(events(b,m,"LoanEnd",p))==[487]
c["loop positive"]+=2
for prop,other in [("line",31),("role","arrow"),("end",31),("hit",None),("binding",None),
                   ("handle","missing"),("endpoints",(m.handle,"unrelated")),("column","x"),("lane","1.2")]:
    alt=replace(m,**{prop:other})
    assert loop_call(b,alt,p) is None,prop
    assert not list(events(b,alt,"Borrow",p)) and not list(events(b,alt,"LoanEnd",p)),prop
    c["loop "+prop]+=1
for prefix in (p.replace('26','30'),p.replace("gets an item","runs out of items"),""):
    assert loop_call(b,m,prefix) is None
    c["loop heading"]+=1
for kind in ("use","cycle"):
    for scale in (0,2):
        other=deepcopy(b)
        other.d.hir[kind]*=scale
        assert loop_call(other,m,p) is None,kind
        c["loop HIR "+kind]+=1
for key,val in [("loan",None),("place",dict(local=138,projection=[]))]:
    alt=deepcopy(b)
    alt.events[443][key]=val
    assert loop_call(alt,m,p) is None
    c["loop "+key]+=1
for tok in [set(),{(895,896)}, {(866,867)}]:
    alt=deepcopy(b)
    alt.d.tokens[m.handle]=tok
    assert loop_call(alt,m,p) is None
    c["loop later y"]+=1
print(sum(c.values()),dict(c))
