"""Split the lifetime of a RefCell guard from the shorter loan through it."""
from rv3_observe import only, quote, READS, LEND
from rv3_arguments import sole
from rv3_borrows import edge_matches, issue_store
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier
from rv3_lending import receiver_chain
from rv3_destruction import single_runtime
from rv3_writes import checked


def guard_user(b,i,j,mutable,guard):
    arg = sole(b,j,READS)
    if arg is None or b.definition(arg)!=j:
        return
    d = call(b,arg)
    target = "std::ops::DerefMut::deref_mut" if mutable else "std::ops::Deref::deref"
    if (not d or d.block["callee"]!=target or d.block.get("call_source")!="OverloadedOperator"
            or d.args.get(1)!=arg or len(d.block["arguments"])!=1 or
            d.block["arguments"][0]["span"]!=b.site(guard)["span"]):
        return
    ref = b.events[d.result]["place"]
    if (ref["projection"] or not b.scratch(ref["local"]) or
            not b.v[ref["local"]]["ref"] or b.v[ref["local"]]["immutable_ref"]==mutable):
        return
    indirection = dict(local=ref["local"],projection=["deref"])
    for end in b.kind["LoanEnd"]:
        if not edge_matches(b,i,end):
            continue
        e = b.events[end]
        pos = e["at"]
        write = only(b.peers(pos,"ReferentWrite",indirection))
        if mutable and write is not None and e["successor"]==[pos[0],pos[1]+1]:
            store = only(b.peers(pos,"Assignment",indirection))
            if store is not None and b.reaches(d.result,store):
                return arg,d.result,end,"after the write",[store,write,checked(b,store)]
        use = call(b,end)
        if (not use or not use.written or use.written[-1]!="method"
                or use.target()!=use.function or 1 not in use.args
                or e["successor"]!=b.events[use.result]["successor"]
                or use.block["arguments"][0]["span"]!=b.site(guard)["span"]):
            continue
        r = b.definition(use.args[1])
        if r is None:
            continue
        adjusted = only(x for x in b.peers(b.events[r]["at"],LEND,indirection) if issue_store(b,x)==r)
        if adjusted is not None and b.reaches(d.result,adjusted):
            return arg,d.result,end,"when "+use.function+" returns",[]


def guard(b,index,c):
    e = b.events[index]
    l = e["place"]["local"]
    if (e["place"]["projection"] or not b.scratch(l) or not c.written
            or c.target()!=c.function or c.written[-1]!="method"
            or c.function not in ("borrow","borrow_mut")
            or c.block["callee"]!="std::cell::RefCell::<T>::"+c.function):
        return
    mutable = c.function=="borrow_mut"
    kind = "RefMut" if mutable else "Ref"
    if not b.v[l]["ty"].startswith("std::cell::"+kind+"<") or not b.v[l]["needs_drop"]:
        return
    i = sole(b,index,LEND)
    if i is None:
        return
    q = b.events[i]
    if (q["kind"]!=("Mut { kind: Default }" if mutable else "Shared") or
            q["place"]!=e["place"] or b.site(i)["span"]!=c.site["span"]):
        return
    j = issue_store(b,i)
    if j is None:
        return
    flow = guard_user(b,i,j,mutable,index)
    if not flow:
        return
    arg,deref,end,until,writing = flow
    origin = only(k for k in b.kind["Borrow"] if not b.events[k]["place"]["projection"]
                  and b.root(b.events[k]["place"]["local"]) and b.events[k]["kind"]=="Shared"
                  and b.site(k)["span"]==c.block["arguments"][0]["span"]
                  and (a:=issue_store(b,k)) is not None and
                  (chain:=receiver_chain(b,k,a)) and chain[0].result==index and chain[1]==1)
    if origin is None:
        return
    for t in b.overlays[1,l]:
        if (t.m.role!="arrow" or t.m.endpoints[0] or t.m.endpoints[1] not in b.d.temp_bindings
                or not on_site(b,index,t.m)):
            continue
        head = quote(c.function+" returns a temporary "+kind+" guard.")
        tail = quote("That borrow ends "+until+".")
        mode = " mutably." if mutable else " immutably."
        notice = t.match([head,quote("Rust borrows this guard"+mode),tail],
                         [head,quote("Rust borrows the guard"+mode),tail],context=qualifier(b,index))
        if not notice:
            continue
        b.record([index,i,j,arg,deref,end],[notice],"borrow of temporary guard until a specific operation")
        holder = b.events[origin]["place"]["local"]
        drop = only(k for k in b.users[l] if b.events[k]["k"]=="DropSite" and b.events[k]["place"]==e["place"])
        for dot,name in anchors(b,holder):
            if not on_site(b,index,dot.m):
                continue
            if writing and on_site(b,writing[0],dot.m):
                hit = dot.match("[Tt]his writes through the mutable RefCell borrow obtained via "+quote(name+"."),
                                "[Tt]he write uses the RefMut obtained via "+quote(name+"."),
                                context=qualifier(b,writing[0]))
                if hit:
                    store,write,operand = writing
                    b.record([store,write],[notice,hit],"referent write through guard from this cell",
                         via=(index,origin,operand))
            if drop is None or single_runtime(b,drop) is None:
                continue
            last = b.events[drop]
            close = only(k for k in b.peers(last["at"],"LoanEnd") if edge_matches(b,origin,k)
                         and b.events[k]["successor"]==last["normal"])
            if close is None or not on_site(b,close,dot.m):
                continue
            stem = "[Tt]he immutable borrow of "+quote(name+" ends")
            ending = dot.match(stem+quote(" when Rust drops the "+kind+" guard."),
                               stem+quote(" at the "+kind+" drop."),context=qualifier(b,close))
            if ending:
                b.record([close],[notice,ending],"original receiver loan lasts to the guard destructor",
                         via=(index,))
        return


def guards(b):
    for j in b.kind["CallResult"]:
        if (b.events[j]["callee"] or "").startswith("std::cell::RefCell::<T>::borrow"):
            c = call(b,j)
            if c:
                guard(b,j,c)
