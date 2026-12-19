"""The projected guard and both of its normal exits must be demonstrable."""
from observe_case import Trial,counts,summary
from rv3_guard_positions import paired_projected
from rv3_end_origins import switch

for name,body,start,view,ends,label,binding in (
    ("box_payload_whole_move_898",4,107,109,[119,171],"*b2","x"),
    ("rv3_call_holder_review",33,67,69,[87,91],"the Right part of definitely","r"),
):
    t=Trial(paired_projected,name,body,start)
    assert set(t.claim[0])=={start,start+1,view,*ends}
    b=t.b
    t.detach(0)
    for before,after in [(label,"different"),("for "+binding,"for other"),
                         ("prevent","enable"),("both paths","one path")]:
        t.wording(before,after)
    t.change(start,"kind","Mut { kind: Default }")
    t.change(start,"place",dict(local=b.events[start]["place"]["local"],projection=[]))
    t.change(start+1,"op","Use")
    t.change(start+1,"place",dict(local=0,projection=[]))
    t.reject([(b.v[b.events[view]["place"]["local"]],"guard_ref",False)],"guard binding")
    t.reject([(b.d.hir,"guard",[])],"guard HIR")
    t.reject([(b.d.hir,"binding",[])],"binding HIR")
    test,=[x for x in ends if switch(b,x)]
    other,=[x for x in ends if x!=test]
    for n in (test,other):
        t.change(n,"loan",0)
        t.change(n,"successor",b.events[n]["at"])
        t.reject([(b.site(n),"span",[0,1])],"guard exit span")
    block=b.blocks[b.events[test]["at"][0]]
    t.reject([(block,"targets",block["targets"][:1])],"guard exit count")
    n=t.claim[1][0][0]
    assert all(t.b.reasons[x] for x in [start,view,*ends])
summary()
