"""Check each of the seven reported multi-line inputs, including unedited outer rows."""
from observe_case import *
from rv3_receiver_order import nested, reservation, steps, inspect
from rv3_words import clauses
from phase64cases import cases
for name,owner,n in cases:
    t=Trial(nested,name,owner,n,expect="receiver activated after multiline input")
    b=t.b
    ph=reservation(b,n)
    ((ids,inner,_,release),)=steps(b,ph)
    i,a,j,end=ids
    assert set(t.claim[0])==set(ph.cuts())
    assert release==inner.function
    opening,mid,again,close=t.claim[1]
    assert mid[0]==again[0] and opening[0]!=mid[0]!=close[0]
    for k in (0,1,3):t.detach(k)
    marks=t.d.marks
    pos=mid[0]
    m=marks[pos]
    icon,=[k for k,h in enumerate(marks) if h.role=="call" and h.handle==m.handle and h.line==m.line]
    for attr,new in (("lane","99999.1"),("line",8888),("hit",None),("column","no"),("role","dot")):
        t.reject([(marks,icon,replace(marks[icon],**{attr:new}))],"icon "+attr)
    for k in (0,3):
        text=marks[t.claim[1][k][0]].words
        target=ph.invoke.function if k else ("call" if "call needs" in text[0] else inner.function)
        t.wording(target,"another",k)
    for s in ("immutable borrow",inner.function):
        t.wording(s,"another",1)
    t.change(n,"kind","Mut { kind: Default }")
    t.change(ph.store,"auto_ref",False)
    t.change(ph.move,"ordinal",99)
    t.change(ph.end,"loan",b.events[i]["loan"])
    t.reject([(ph.invoke.block,"callee","example::other")],"outer method")
    t.reject([(b.raw["loans"][b.events[n]["loan"]],"activate",b.events[n]["at"])],"activation time")
    t.reject([(t.d.hir,"use",[])],"uses")
    t.reject([(t.d.hir,"argument",[])],"argument span")
    t.change(i,"kind","Mut { kind: Default }")
    t.change(i,"place",dict(local=0,projection=[]))
    t.change(end,"loan",b.events[n]["loan"])
    t.change(end,"successor",b.events[ph.end]["successor"])
    t.change(a,"op","Use")
    t.change(j,"ordinal",99)
    t.reject([(inner.block,"callee","example::unrelated")],"inner call")
    t.reject([(inner.block,"targets",[])],"broken path")
    for modes in [(0,),(1,),(0,1)]:
        broken=m.words.copy()
        for s in modes:
            x,y=mid[s+1][0],again[s+1][0]
            seq=clauses(m.words[s])
            seq[x],seq[y]=seq[y],seq[x]
            broken[s]=" ".join(seq)
        edits=[(marks,k,replace(marks[k],words=broken)) for k in (pos,icon)]
        t.reject(edits,"end before read "+str(modes))
        originals=[marks[k] for k in (pos,icon)]
        try:
            for _,k,v in edits:marks[k]=v
            t.d.issues.clear()
            inspect(t.d)
            assert [w["mark"] for w in t.d.issues if w["issue"]=="multiline receiver input"]==[m.id]
            counts["reversal flagged "+str(modes)]+=1
        finally:
            marks[pos],marks[icon]=originals
summary()
