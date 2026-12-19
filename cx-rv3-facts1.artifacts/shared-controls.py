"""One link, three scopes. The binder must follow the particular written use."""
from observe_case import Trial, summary, only
from rv3_arguments import arguments

for i in (12,34,102):
    a = Trial(arguments,"box_contents_maybe_moved_join_921",6,i)
    arrow,dot = (a.b.by_target[q].m for q,*_ in a.claim[1])
    h = dot.handle
    assert arrow.endpoints[0]==h and h not in a.b.addressed
    key = a.b.binding(dot,h)
    assert key==dot.binding and key.local==a.b.events[i]["place"]["local"]
    x,y = a.b.site(i)["span"]
    rewrite = only(j for j,r in enumerate(a.d.hir["use"]) if (x,y)==r[:2] and
                   r[4:7]==(key.body,key.start,key.stop))
    uses = a.d.hir["use"]
    u = uses[rewrite]
    for sibling in a.d.declared[h]:
        if sibling==key:
            continue
        assert sibling.name==key.name and sibling.local!=key.local
        forged = u[:5]+(sibling.start,sibling.stop)+u[7:]
        a.reject([(uses,rewrite,forged)],"different declaration")
        a.reject([(a.d.hir,"use",uses+[forged])],"ambiguous token")
    a.reject([(a.d.tokens,h,a.d.tokens[h]-{(key.start,key.stop)})],"lost declaration link")
    a.reject([(a.d.tokens,h,a.d.tokens[h]-{(x,y)})],"lost use link")
    a.detach(0)
    a.detach(1)
summary()
