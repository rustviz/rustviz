"""Reborrows projected from a match, an operator, or a reference assignment."""
from rv3_arguments import sole, operator
from rv3_borrows import issue_store
from rv3_calls import call
from rv3_contact import anchors, column, on_site, qualifier
from rv3_observe import only, quote, READS
from rv3_transfers import using, payload
from rv3_writes import written


def starts(b,i,t,name):
    return t.match("[Tt]he immutable borrow of "+quote(name+" starts here."),
                   quote(name+" borrowed (immutable)."),context=qualifier(b,i))


def by_pattern(b,i,j):
    q = b.events[i]
    l = q["place"]["local"]
    dest = q["store"]["local"]
    piece = payload(b,i)
    if (not piece or piece[1]!=1 or piece[2]["arity"]!=1 or piece[-1]
            or q["place"]["projection"][0]!="deref" or not b.root(dest)):
        return
    title = piece[2]["name"]
    if b.root(l):
        for t in b.overlays[1,dest]:
            if t.m.role!="arrow" or not on_site(b,i,t.m):
                continue
            source = column(b,l,t.m,0)
            name = column(b,dest,t.m,1)
            if not source or not name:
                continue
            desc = "the "+title+" part of *"+source
            hit = t.match(quote(name+" receives an immutable reference to "+desc+"."),
                          quote(desc+" borrowed for "+name+" (immutable)."),context=qualifier(b,i))
            if hit:
                b.record([i,j],[hit],"reference to selected payload behind named reference")
                return
        return
    first = only(b.defs[l])
    if first is None or not b.scratch(l) or not b.reaches(first,i):
        return
    issue = only(k for k in b.peers(b.events[first]["at"],"Borrow") if issue_store(b,k)==first)
    if (issue is None or b.events[issue]["kind"]!="Shared" or b.events[issue]["place"]["projection"]
            or not any(h[4]==b.owner and list(h[:2])==b.site(issue)["span"] for h in b.d.hir["address"])):
        return
    src = b.events[issue]["place"]["local"]
    for t,owner in anchors(b,src):
        if not on_site(b,issue,t.m):
            continue
        root = starts(b,issue,t,owner)
        if not root:
            continue
        b.record([issue,first],[root],"immutable borrow of match input")
        for u,name in anchors(b,dest):
            if not on_site(b,i,u.m):
                continue
            desc = quote(name+" holds an immutable reference to the value in "+owner+"’s "+title+" variant.")
            hit = u.match(desc,desc,context=qualifier(b,i))
            if hit:
                b.record([i,j],[root,hit],"pattern reference through borrowed scrutinee",
                         via=(issue,))
                return


def forwarded(b,i,j):
    q = b.events[i]
    l = q["place"]["local"]
    if q["place"]["projection"]!=["deref"] or not b.root(l):
        return
    n = sole(b,j)
    if n is None:
        return
    read = b.events[n]
    if read["k"]=="Borrow" and read["kind"]=="Shared" and not read["place"]["projection"]:
        # A comparison takes a reference to this reborrow.
        ref = issue_store(b,n)
        arg = sole(b,ref,READS) if ref is not None else None
        c = call(b,arg) if arg is not None else None
        if not c or operator(b,c) not in (">",">=","<","<=","==","!="):
            return
        pos = b.events[arg]["ordinal"]
        if pos not in (1,2) or c.block["arguments"][pos-1]["span"]!=b.site(i)["span"]:
            return
        for t,name in anchors(b,l):
            if not on_site(b,i,t.m):
                continue
            hit = starts(b,i,t,"*"+name)
            if hit:
                b.record([i,j],[hit],"reborrow used by comparison")
                return
    elif read["k"] in READS and b.definition(n)==j and read["copy_type"]:
        store = only(k for k in b.peers(read["at"],"Assignment") if using(b,k)==n)
        if store is None:
            return
        out = b.events[store]["place"]
        op = written(b,store)
        if (not op or op[-1]!="assign" or list(op[10:12])!=b.site(i)["span"]
                or out["projection"] or not b.v[out["local"]]["immutable_ref"]):
            return
        dest = out["local"]
        for t in b.overlays[0,l]:
            if t.m.role!="arrow" or not on_site(b,i,t.m):
                continue
            src = column(b,l,t.m,0)
            name = column(b,dest,t.m,1)
            if not src or not name:
                continue
            hit = t.match(quote(name+" receives an immutable reference to *"+src+"."),
                          quote("*"+src+" borrowed for "+name+" (immutable)."),context=qualifier(b,i))
            if not hit:
                continue
            for dot,label in anchors(b,dest):
                if label!=name or not on_site(b,store,dot.m):
                    continue
                text = " an immutable reborrow through "+src+"."
                cite = dot.match(quote(name+" now holds"+text),quote(name+" gets"+text),
                                 context=qualifier(b,store))
                if cite:
                    b.record([i,j,n,store],[hit,cite],"reborrow supplied to reference assignment")
                    return


def reborrows(b):
    for i in b.kind["Borrow"]:
        q = b.events[i]
        if (b.rows[i]["rule"] or b.reasons[i] or q["kind"]!="Shared"
                or not q["place"]["projection"] or not b.v[q["place"]["local"]]["immutable_ref"]
                or q["store"]["projection"] or not b.v[q["store"]["local"]]["immutable_ref"]):
            continue
        j = issue_store(b,i)
        if j is not None:
            by_pattern(b,i,j)
            forwarded(b,i,j)
