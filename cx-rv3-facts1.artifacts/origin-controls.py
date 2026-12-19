"""Require the exact loan, token, argument and edge for a disambiguated end."""
from observe_case import Trial,summary,counts
from rv3_end_origins import distinguish
from rv3_borrows import edge_matches


def trial(name,body,n,issue,assignment,use,move,role="dot"):
    # Isolate one physical carrier. An intact arrow can independently prove the same end.
    def prove(b):
        for index in (b.participants,b.overlays):
            for k,views in index.items():
                index[k]=[v for v in views if v.m.role==role]
        distinguish(b)
    a=Trial(prove,name,body,n)
    assert edge_matches(a.b,issue,n)
    assert a.d.marks[a.claim[1][0][0]].role==role
    assert list(a.claim[0])==[n]
    if role=="dot":
        a.detach(0)
    a.change(n,"successor",[0,0])
    a.change(n,"place",dict(local=0,projection=[]))
    a.change(issue,"kind","Mut")
    a.change(issue,"place",dict(local=0,projection=[]))
    a.change(assignment,"place",dict(local=0,projection=[]))
    if use is not None:
        a.change(use,"kind","Mut")
        a.change(use,"place",dict(local=0,projection=["deref"]))
        a.change(issue,"region",a.b.events[use]["region"])
    a.change(move,"ordinal",3)
    a.change(move,"op","Cast")
    a.change(move,"move_out",[])
    a.change(move,"copy_type",False)
    return a


f="rv3_v2_iterator_contents"
for role in ("dot","arrow"):
    a=trial(f,4,131,110,111,112,118,role)
    a.wording("from L11","from L12",0)
    a.wording("from L11","for values[1]",0)
    a.change(131,"loan",6)
a=trial(f,4,142,132,133,None,135)
a.wording("for values[1]","for values[0]",0)
a.wording("for values[1]","from L11",0)
a.change(142,"loan",5)
g="geometry_1907/rv3_1907_1127_35_arrow_along_leg"
for role in ("dot","call"):
    a=trial(g,6,61,44,45,46,57,role)
    a.wording("for a in longest","for b in longest",0)
    a.wording("for a in longest","for a in length",0)
    a.change(57,"ordinal",2)
    a=trial(g,6,62,50,51,52,58,role)
    a.wording("for b in longest","for a in longest",0)
    a.change(58,"ordinal",1)


# Check the physical end of the branch and exact outcome. Same
# condition row but the other leg, and the closing brace instead of
# the physical join, must fail.
from dataclasses import replace
from rv3_end_origins import placement
for num,owner,n,label,wrong in [
    (875,11,212,"selected branch entry","100.0/116.0/129.1"),
    (898,9,391,"for loop exhaustion",None),
    (1645,27,121,"selected branch entry","49.1"),
    (1727,13,145,"loop test exit at drawn join",None),
    (2289,22,592,"selected branch entry","208.0/452.1")]:
    name="generated/seed97001_%06d"%num
    import sys
    a=Trial(distinguish,name,owner,n,tag="generated-"+sys.argv[1])
    m=a.d.marks[a.claim[1][0][0]]
    assert placement(a.b,n,m)==label
    a.detach(0)
    a.change(n,"successor",[0,0])
    if wrong:
        a.reject([(a.d.marks,a.claim[1][0][0],replace(m,lane=wrong))],"other leg")
    else:
        for line in (m.line-1,m.line+1):
            a.reject([(a.d.marks,a.claim[1][0][0],replace(m,line=line,end=line))],"moved exit")
    if num==898:
        a.wording("When the loop runs out of items","On each pass",0)
    if num==1645:
        a.wording("is true","is false",0)
    if num==1727:
        a.reject([(a.d.strokes,j,(replace(s,end=s.end+1),z))for j,(s,z) in enumerate(a.d.strokes)
                  if s.handle==m.handle and s.lane=="131.1" and s.end==m.line],"join lacks exit lane")
summary()
