"""Assignment subjects proved independently from the *written*
assignment, branch condition and actual transfers into the holder."""
from observe_case import rb,base,Body,pointer_targets,replace,counts,summary
from rv3_branch_borrow import inspect,transfer,receipt
import sys

v=base/sys.argv[1]
for name in ("edition2024/chain_assigns_mut_ref_603","edition2024/chain_assigns_ref_603",
             "fubatch4_cond_assign_ref_loop_slant"):
    d=rb.Drawing(v,v/(name+".rs.z"))
    inspect(d)
    assert not d.issues and d.stats["borrow by assignment"]
    b=Body(d,d.bodies[3],list(pointer_targets(d)))
    matched=[]
    for j in b.kind["Assignment"]:
        p=transfer(b,j)
        if p:
            marks=[i for i,m in enumerate(d.marks) if receipt(b,p,m)]
            if marks:matched.append((j,p,marks))
    assert len(matched)==1
    j,p,marks=matched[0]
    counts["positive"]+=1
    ids=p[-1]
    print(name,b.body,p[:5],marks,[(b.events[i]["k"],b.events[i]["at"],b.source(i)) for i in ids])

    def damage(seq,at,value,why):
        original=seq[at]
        assert value!=original
        try:
            seq[at]=value
            d.issues=[]
            d.departures={}
            inspect(d)
            assert d.issues,(name,why,at)
            counts[why]+=1
        finally:
            seq[at]=original

    for i in marks:
        m=d.marks[i]
        for prop,val in (("role","dot"),("column","s2"),("line",3),("end",23),
                         ("lane","77.3"),("lane",""),("binding",None),("endpoints",(None,None))):
            damage(d.marks,i,replace(m,**{prop:val}),prop)
        for style in (0,1):
            pairs=[("L"+str(p[3]),"L11"),(" r "," t "),(" s "," x "),("can’t","can"),
                   ("immutabl" if p[4] else "mutabl","mutabl" if p[4] else "immutabl")]
            for before,after in pairs:
                assert before in m.words[style],(before,m)
                words=list(m.words)
                words[style]=words[style].replace(before,after)
                damage(d.marks,i,replace(m,words=words),"words "+str(style))

    first,stored,reborrow,forward,j,moved=ids
    for index,key,value in [(first,"kind","Fake"),(reborrow,"kind","Fake"),
                            (stored,"op","Cast"),(forward,"op","Cast"),(j,"op","Cast"),
                            (moved,"ordinal",3),(moved,"move_out",[]),
                            (moved,"copy_type",not b.events[moved]["copy_type"])]:
        original=next(q for q in b.raw["events"] if q==b.events[index])
        damage(original,key,value,key)
    for key in ("operation","address","use"):
        damage(d.hir,key,[],"HIR "+key)
summary()
