"""Index expressions tied to the actual HIR base, key, and selected referent."""
from rv3_observe import only, quote, READS
from rv3_contact import anchors, access_name, column, on_site, qualifier
from rv3_arguments import sole
from rv3_borrows import issue_store, edge_matches
from rv3_lending import endpoint
from rv3_calls import call
from rv3_transfers import using
from rv3_receipts import inputs
from rv3_results import parameter


def staged_bound(b,stage,idx):
    n = using(b,stage)
    if n is None or b.events[n]["k"]!="Copy" or not b.events[n]["copy_type"]:
        return
    e = b.events[n]
    if e["place"]["projection"]:
        return
    for t,name in anchors(b,e["place"]["local"]):
        if not on_site(b,n,t.m):
            continue
        hit = t.match("[Tt]his copies the value in "+quote(name+"."),"[Cc]opy from "+quote(name+"."),
                      context=qualifier(b,n))
        if hit:
            b.record([stage,n,idx],[hit],"copied input to written index expression")
            return


def bounds(b,c):
    item = c.args.get(2)
    if item is None:
        return
    start = b.definition(item)
    if start is None:
        return
    if "Desugaring(RangeExpr)" not in b.site(start)["lowering"]:
        staged_bound(b,start,item)
        return
    for read in (inputs(b,start) or {}).values():
        stage = b.definition(read)
        if stage is not None:
            staged_bound(b,stage,read)


def builtin(b,i):
    q = b.events[i]
    j = issue_store(b,i)
    if j is None or q["kind"]!="Shared" or q["store"]["projection"]:
        return
    path = q["place"]["projection"]
    if (len(path)!=2 or path[0]!="deref" or not isinstance(path[1],dict)
            or "index" not in path[1]):
        return
    idx = path[1]["index"]
    src,dest = q["place"]["local"],q["store"]["local"]
    left,right = b.site(i)["span"]
    operation = only(r for r in b.d.hir["operation"] if r[4]==b.owner and r[-1]=="index" and
                     left<r[0] and right==r[1] and b.d.source[left:r[0]].strip()==b"&")
    origin = only(b.defs[idx])
    if (not operation or origin is None or not b.reaches(origin,i)
            or b.site(origin)["span"]!=list(operation[10:12])):
        return
    for t in b.overlays[0,src]:
        if t.m.role!="arrow" or not on_site(b,i,t.m):
            continue
        name = column(b,src,t.m,0)
        other = column(b,dest,t.m,1)
        if not name or not other:
            continue
        full = "the indexed element of *"+name
        hit = t.match(quote(other+" receives an immutable reference to "+full+"."),
                      "[Tt]"+quote(full[1:]+" borrowed for "+other+" (immutable)."),context=qualifier(b,i))
        if hit:
            b.record([i,j],[hit],"reference to the indexed element of a slice")
            return


def adjustment(b,c,address):
    path = []
    pos = c.result
    while True:
        if not b.v[b.events[pos]["place"]["local"]]["immutable_ref"]:
            return
        q = sole(b,pos)
        if q is None or q in path:
            return
        e = b.events[q]
        if e["k"] in READS:
            if not path or b.definition(q)!=pos:
                return
            outer = call(b,q)
            slot = e["ordinal"]
            if (not outer or outer.args.get(slot)!=q or not outer.argument(slot-1)
                    or outer.argument(slot-1)[:2]!=address[:2]
                    or outer.block["arguments"][slot-1]["span"]!=list(address[:2])):
                return
            return [*path,q],None,(outer,slot)
        if (e["kind"]!="Shared" or e["k"]!="Borrow" or e["place"]["projection"]!=["deref"]
                or e["store"]["projection"] or b.site(q)["span"]!=list(address[:2])):
            return
        pos = issue_store(b,q)
        if pos is None:
            return
        path.extend([q,pos])
        l = e["store"]["local"]
        if not l or b.root(l):
            return path,l,None


def finish(b,i,steps,dest,outer,expr):
    q = b.events[i]
    l = q["place"]["local"]
    for t,_ in anchors(b,l):
        if not on_site(b,i,t.m):
            continue
        source = access_name(b,i,t.m)
        if not source:
            continue
        base = source.lstrip("*")
        context = qualifier(b,i)
        if outer or dest==0:
            verb = "reborrow" if source.startswith("*") else "borrow"
            hit = t.match(quote("Rust "+verb+"s "+source+" immutably for "+expr+"."),
                          "[Ii]mmutable "+quote(verb+" of "+source+" for "+expr+"."),context=context)
            if not hit:
                continue
            if outer:
                c,slot = outer
                arg = parameter(c,slot)
                if not arg:
                    continue
                for fn in c.names():
                    where = arg+" in "+fn
                    receipt = t.match(quote(where+" receives an immutable reborrow of "+expr+"."),
                                      "[Ii]mmutable reborrow of "+quote(expr+" for "+where+"."),context=context)
                    if receipt:
                        b.record(steps,[hit,receipt],"indexed reborrow passed to parameter")
                        return
                continue
        for u in b.overlays[0,l]:
            if u.m.role!="arrow" or t.m.handle!=u.m.endpoints[0] or not on_site(b,i,u.m):
                continue
            if dest==0:
                if u.m.endpoints[1] or not b.v[0]["immutable_ref"]:
                    continue
                text = quote(" an immutable reference into "+base+".")
                receipt = u.match("[Tt]his function returns"+text,"[Rr]eturn"+text,context=context)
            else:
                name = column(b,dest,u.m,1)
                if not name:
                    continue
                purpose = f" for {expr} to supply {name}."
                hit = t.match(quote(f"Rust borrows {source} immutably" + purpose),
                              "[Ii]mmutable borrow of " + quote(source + purpose), context=context)
                text = quote(" an immutable reference into "+base+".")
                receipt = u.match(quote(name)+" now holds"+text,quote(name)+" gets"+text,context=context)
            if hit and receipt:
                b.record(steps,[hit,receipt],"borrow and indexed reference received")
                if dest:
                    for n in b.kind["LoanEnd"]:
                        if not b.reasons[n] and not b.rows[n]["rule"] and edge_matches(b,i,n):
                            endpoint(b,i,n,[" used for "+name])
                return


def indexed(b,j):
    e = b.events[j]
    if e.get("callee")!="std::ops::Index::index" or e["place"]["projection"]:
        return
    c = call(b,j)
    if (not c or 1 not in c.args or c.block.get("call_source")!="OverloadedOperator"
            or len(c.block["arguments"])!=2):
        return
    ref = b.definition(c.args[1])
    if ref is None:
        return
    i = only(q for q in b.peers(b.events[ref]["at"],"Borrow") if issue_store(b,q)==ref)
    if i is None or b.events[i]["kind"]!="Shared":
        return
    base,key = (x["span"] for x in c.block["arguments"])
    op = only(r for r in b.d.hir["operation"] if r[-1]=="index" and r[4]==b.owner
              and list(r[6:8])==base and list(r[10:12])==key and r[1]==c.site["span"][1])
    if op and base==b.site(i)["span"]:
        return c,ref,i,op


def indexing(b):
    for i in b.kind["Borrow"]:
        if not b.rows[i]["rule"] and not b.reasons[i]:
            builtin(b,i)
    for j in b.kind["CallResult"]:
        chain = indexed(b,j)
        if not chain:
            continue
        c,ref,i,op = chain
        bounds(b,c)
        addr = only(a for a in b.d.hir["address"] if a[4]==b.owner and a[1]==op[1]
                    and a[0]<op[0] and b.d.source[a[0]:op[0]].strip()==b"&")
        if not addr:
            continue
        onward = adjustment(b,c,addr)
        if onward:
            steps,dest,outer = onward
            finish(b,i,[i,ref,c.args[1],j,*steps],dest,outer,b.d.source[op[0]:op[1]].decode())
