"""Resolve mut declarations including the exact HIR and debug spans.
The complete matching and mutation logic is shared with tokens68-controls.
This standalone run also works on the previous XML reader.
"""
from observe_case import *
from rv3_bound_dots import rows as supports
from copy import deepcopy
root=base/sys.argv[1]
c=Counter()

def load(file):
    return rb.Drawing(root, root/(file+".rs.z"))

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


assert c["mut positive"]
print(sum(c.values()),dict(c))
