"""Check both citations under one exact heading and the receipt/limit
which introduces that heading. Re-create bodies from the edited inputs.
"""
from observe_case import *
from rv3_link_issuance import starts
from rv3_link_active_inputs import active_inputs
from rv3_borrows import issued
from links.svg_replays import run


def scenarios():
    for file,o,i,name in [('arm_ref_binding_passed_on_1327',6,22,"x1"),
                           ('assign_arm_ref_binding_1327',3,75,"x")]:
        yield starts,file,o,i,[
            ("Some arm","None arm"), ("*"+name,"*other"),
            (name+" now holds","other now holds",name+" gets","other gets"),
            ("immutable reference","mutable reference"),
            ("immutable borrow of","mutable borrow of","(immutable)","(mutable)")]
    for i in (23,0):
        yield active_inputs,"fork_release_marks_1884",8,i,[
            ("second is true","first is true"), ("second is true","second is false"),
            ("last direct use","next direct use"),("current reference in r","current reference in v"),
            ("*r","*q"), ("write","read"), ("ends when","remains when","ends on","remains on"),
            ("This call borrows","This call moves","for the call","for a different call")]


def controls():
    for rule,file,o,i,edits in scenarios():
        x=Trial(rule,file,o,i)
        b=x.b
        x.detach(0)
        n,ca,cb=x.claim[1][0]
        m=x.d.marks[n]
        assert ca==cb==[0,2 if rule==starts else 3]
        for change in edits:
            if len(change)==2:
                x.wording(*change,0)
            else:
                for style,(a,z) in enumerate((change[:2],change[2:])):
                    text=list(m.words)
                    text[style]=text[style].replace(a,z)
                    x.reject([(x.d.marks,n,replace(m,words=text))],"exact clause "+str(style))
        for style in (0,1):
            full=list(m.words)
            left,right=full[style].split(". ",1)
            part,rest=right.split(". ",1)
            full[style]=part+". "+left+". "+rest
            x.reject([(x.d.marks,n,replace(m,words=full))],"swapped "+str(style))
        for key,v in (("role","call"),("endpoints",("different",None)),("column","unknown")):
            x.reject([(x.d.marks,n,replace(m,**{key:v}))],key)
        if rule==starts:
            local=b.events[i]["place"]["local"]
            intro=only(b.defs[local])
            first=issued(b,intro)
            x.change(i,"place",dict(local=local,projection=[]))
            x.change(first,"store",dict(local=0,projection=[]))
            x.change(intro,"op","Use")
            x.reject([(b.v[local],"immutable_ref",False)],"different mutability")
        else:
            x.change(25,"place",dict(local=0,projection=[]))
            x.change(25,"at",[6,1])
            x.change(23,"region",99999)
            x.change(27,"ordinal",0)
            x.change(24,"op","Use")
            x.reject([(x.d.hir,"argument",[])],"absent actual argument")
            x.reject([(x.d.hir,"application",[])],"absent actual call")
            x.reject([(x.d.hir,"use",[])],"absent holder use")
            span=tuple(b.site(23)['span'])
            x.reject([(x.d.tokens,m.handle,x.d.tokens[m.handle]-{span})],"absent holder token")
    summary()


if __name__=="__main__":
    if sys.argv[2:] == ["svg"]:
        run([(f,o,i,0,[*edits,"row","column","hidden","role"]) for _,f,o,i,edits in scenarios()])
    else:
        controls()
