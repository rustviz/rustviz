"""Check vector reborrows and repeated element descriptions on the lender.

The array in the expansion and the written element list are checked
independently. In particular, two entries may borrow the same local.
"""
from collections import Counter, defaultdict

from rv3_arguments import sole
from rv3_borrows import erased, issued, macro_call, mut_required
from rv3_calls import call
from rv3_contact import access_name, on_site, qualifier, resolved_use
from rv3_indexing import indexed
from rv3_observe import Body, only, pointer_targets, quote, READS
from rv3_receipts import inputs
from rv3_results import vec_array
from rv3_transfers import noncopy, using


def elements(b,c):
    """Return (array writer, index, operand, unique producer, source span).
    Require the exact boxed array passed to the standard builder."""
    j=c.result
    mac=macro_call(b,j)
    if not mac or mac[1]!="vec":
        return
    stage=vec_array(b,c)
    if stage is None:
        return
    e=b.events[stage]
    n=e["aggregate"]["arity"]
    actual=inputs(b,stage)
    hir=only(r for r in b.d.hir["product_expr"] if r[4]==b.owner and
             r[:2]==mac[2] and r[6:]==("array",n))
    if not actual or not hir or not n:
        return
    parts=[r for r in b.d.hir["member_expr"] if r[4:6]==hir[4:6]]
    if len(parts)!=n or {r[6] for r in parts}!=set(range(n)):
        return
    spans={r[6]:r[:2] for r in parts}
    # The MIR assignment into the allocation and the subsequent move
    # out of it are both required. A box of the same type isn't enough.
    sent=c.args[1]
    step=b.definition(sent)
    src=using(b,step)
    box=e["place"]["local"]
    origin=only(i for i in b.defs[box] if not b.events[i]["place"]["projection"])
    if (src is None or origin is None or not call(b,origin)
            or b.events[src]["place"]!=dict(local=box,projection=[])
            or not noncopy(b.events[src]) or not noncopy(b.events[sent])
            or b.events[src]["type"]!=b.events[origin]["type"]
            or b.events[sent]["type"]!=b.events[step]["type"]
            or sole(b,step,READS)!=sent or macro_call(b,origin)!=mac):
        return
    for idx,operand in actual.items():
        item=b.events[operand]
        writer=b.definition(operand)
        if (writer is None or sole(b,writer,READS)!=operand or item["k"]!="Move"
                or not item["move_out"] or b.events[writer]["type"]!=item["type"]
                or tuple(b.site(writer)["callsite"])!=spans[idx] or macro_call(b,operand)!=mac):
            continue
        x,z=spans[idx]
        if not hir[0]<=x<z<=hir[1]:
            continue
        ty=erased(item["type"])
        array=f"[{ty}; {n}]"
        if (erased(e["type"])!=array or erased(b.events[j]["type"])!=f"std::vec::Vec<{ty}>"
                or any(erased(b.events[k]["type"])!=f"std::boxed::Box<std::mem::MaybeUninit<{array}>>"
                       for k in (origin,step))):
            continue
        yield stage,idx,operand,writer,spans[idx]


def loan(b,j,span):
    """Trace a reference back through a possible reborrow of *tmp."""
    i=issued(b,j)
    if i is None or tuple(b.site(i)["span"])!=span or b.site(i)["macros"]:
        return
    path=[i,j]
    ev=b.events[i]
    p=ev["place"]
    l=p["local"]
    shared=ev["kind"]=="Shared"
    if b.scratch(l) and p["projection"]==["deref"]:
        prev=only(b.defs[l])
        if prev is None or sole(b,prev)!=i:
            return
        before=issued(b,prev)
        if before is None:
            return
        first=b.events[before]
        if (first["kind"]!=ev["kind"] or first["store"]!=dict(local=l,projection=[])
                or tuple(b.site(before)["span"])!=span or first["region"]==ev["region"]
                or erased(b.events[prev]["type"])!=erased(b.events[j]["type"])):
            return
        path=[before,prev,*path]
        p=first["place"]
        l=p["local"]
    a=path[0]
    # For a reference to an indexed place the actual user column is
    # the receiver of Index::index. Its loan isn't the vector input.
    via=[]
    actor=a
    if b.scratch(l) and p["projection"]==["deref"] and shared:
        call_site=only(b.defs[l])
        out=indexed(b,call_site) if call_site is not None else None
        if not out or sole(b,call_site)!=a or len(path)!=4:
            return
        c,ref,actor,op=out
        if (op[1]!=span[1] or op[0]<=span[0] or
                not any(r[:2]==span and r[4]==b.owner for r in b.d.hir["address"])):
            return
        via=[actor,ref,c.args[1],call_site]
        l=b.events[actor]["place"]["local"]
    if not b.root(l) or not resolved_use(b,l,list(span),False):
        return
    if not via and b.events[a]["loan"] is None:
        return
    return path,via,actor,"immutable" if shared else "mutable"


def members(b,n,w,span,fields=()):
    """Follow a written struct field down to its reference-valued input.
    Field spelling, index, unique use and the two spans must agree."""
    if b.events[w].get("op")=="Ref":
        yield n,w,span,fields
        return
    agg=b.events[w].get("aggregate")
    if not agg or agg["kind"]!="struct":
        return
    hir=only(r for r in b.d.hir["product_expr"] if r[4]==b.owner and
             r[:2]==span and r[6:]==("struct",agg["arity"]))
    actual=inputs(b,w)
    if not hir or not actual or len(agg["fields"])!=agg["arity"]:
        return
    for idx,operand in actual.items():
        name=agg["fields"][idx]
        part=only(r for r in b.d.hir["member_expr"] if r[4:6]==hir[4:6] and r[6]==name)
        child=b.definition(operand)
        item=b.events[operand]
        if (not part or not span[0]<part[0]<part[1]<span[1] or child is None
                or sole(b,child,READS)!=operand or item["k"]!="Move" or not item["move_out"]
                or b.events[child]["type"]!=item["type"]
                or tuple(b.site(child)["callsite"])!=part[:2]):
            continue
        yield from members(b,operand,child,part[:2],(name,*fields))


def shared_field(b, operand, writer, span):
    """A shared borrow through a shared reference can lack a BorrowSet
    index. For a written field, prove both Ref assignments, their unique
    uses, and the original parameter or binding. Do not infer a loan
    interval or give the link reader an unindexed loan.
    """
    part = b.events[operand]
    if (not part["copy_type"] or part["op"] != "Aggregate"
            or not any(h[:2] == span and h[4] == b.owner for h in b.d.hir["address"])):
        return
    second = issued(b, writer)
    if second is None:
        return
    use = b.events[second]
    tmp = use["place"]["local"]
    if (not b.scratch(tmp) or use["place"]["projection"] != ["deref"]
            or use["kind"] != "Shared" or use["loan"] is not None
            or use["store"] != part["place"] or part["place"]["projection"]):
        return
    store = only(b.defs[tmp])
    if store is None or sole(b, store) != second:
        return
    first = issued(b, store)
    if first is None:
        return
    start = b.events[first]
    source = start["place"]["local"]
    if (start["place"]["projection"] != ["deref"] or start["kind"] != "Shared"
            or start["loan"] is not None or start["region"] == use["region"]
            or start["store"] != dict(local=tmp, projection=[])
            or not b.root(source) or not b.v[source]["immutable_ref"]
            or b.v[source]["ty"] != b.v[tmp]["ty"] or b.v[tmp]["ty"] != erased(part["type"])
            or not resolved_use(b, source, list(span), False)):
        return
    path = [first, store, second, writer]
    if any(tuple(b.site(i)["span"]) != span or b.site(i)["macros"] for i in path):
        return
    return path, [], first, "immutable"


def source_note(b,maker,idx,path,via,actor,kind,fields):
    root=b.events[actor]["place"]
    i=path[0]
    for t in b.participants[root["local"]]:
        m=t.m
        if m.role=="call":
            if not any(other.m.role=="dot" and other.m.handle==m.handle
                       and other.m.line==m.line and other.m.lane==m.lane
                       and other.words==t.words for other in b.participants[root["local"]]):
                continue
        elif m.role!="dot":
            continue
        if (not on_site(b,i,m) or not on_site(b,maker,m)
                or not (label:=access_name(b,actor,m))):
            continue
        name="the target of index’s result" if via else label
        part="".join("field "+quote(x)+" of " for x in fields)
        pos=str(idx)
        subject=quote(name)
        if len(path)==4:
            if not via:
                from rv3_link_vector_holds import holding
                pair = holding(b, t, maker, idx, actor, path[2], fields)
                if pair:
                    yield pair
                    continue
            how="immutably" if kind=="immutable" else "mutably"
            full=r"Rust reborrows "+subject+" "+how+" for "+part+"element "+pos+r" of the new vector\."
            short=("[Ii]mmutable" if kind=="immutable" else "[Mm]utable")
            brief=short+" reborrow of "+subject+" for "+part+"vector element "+pos+r"\."
        else:
            article="an" if kind=="immutable" else "a"
            stem=kind+" reference to "+subject
            full="[Tt]his provides "+article+" "+stem+" for "+part+"element "+pos+r" of the new vector\."
            brief="[Aa]"+article[1:]+" "+stem+" supplies "+part+"element "+pos+r" of the new vector\."
        element=t.match(full,brief,context=qualifier(b,i))
        if not element:
            continue
        if via:
            yield element
            continue
        required=kind=="mutable" and mut_required(b,m,root)
        why=quote(" (requires mut on "+name+")") if required else ""
        note=quote(", requires mut on "+name) if required else ""
        start=t.match("[Tt]he "+kind+" borrow of "+subject+" starts here"+why+r"\.",
                      subject+r" borrowed \("+kind+note+r"\)\.",context=qualifier(b,i))
        if start and all(start[k][0]<element[k][0] for k in (1,2)):
            yield element


def inspect(d):
    """Catch a repeated vector sentence and a misplaced reborrow,
    including a changed ordinal in just one style."""
    candidates={k for k,m in enumerate(d.marks) if m.hit and any(
        "of the new vector" in s or "for vector element" in s
        or "vector element" in s.lower() and "holds this reference" in s for s in m.words)}
    if not candidates:
        return
    targets=list(pointer_targets(d))
    found=defaultdict(set)
    by_target={t.target:t for t in targets}
    for body in d.bodies.values():
        if not any(q.get("callee")=="std::boxed::box_assume_init_into_vec_unsafe"
                   for q in body["blocks"]):
            continue
        b=Body(d,body,targets)
        for j in b.kind["CallResult"]:
            if b.events[j]["callee"]!="std::boxed::box_assume_init_into_vec_unsafe":
                continue
            c=call(b,j)
            if not c:
                continue
            for _,idx,n,w,span in elements(b,c):
                for operand,writer,part,fields in members(b,n,w,span):
                    route=loan(b,writer,part)
                    if not route and fields:
                        route=shared_field(b,operand,writer,part)
                    if not route:
                        continue
                    path,via,actor,kind=route
                    if b.events[operand]["copy_type"]!=(kind=="immutable"):
                        continue
                    for k,full,brief in source_note(b,j,idx,path,via,actor,kind,fields):
                        for style,where in enumerate((full,brief)):
                            # A pronoun requires its preceding start in the
                            # ledger. The last sentence is the receipt.
                            text=by_target[k].words[style][sum(where)-1]
                            found[k,style,text].add((b.body,tuple(b.site(j)["callsite"])))
    for t in targets:
        if t.target not in candidates:
            continue
        for style,words in enumerate(t.words):
            seen=Counter(words)
            for text,count in seen.items():
                _,body=text
                reborrow=("reborrow" in body and
                          ("vector element" in body or "of the new vector" in body))
                holding=("holds this reference" in body and
                         ("vector element" in body.lower() or "of the new vector" in body))
                repeated=(" reference to " in body and "of the new vector" in body and count>1)
                if not reborrow and not repeated and not holding:
                    continue
                # Multiple vec! expressions on the same line can legitimately
                # describe the same position. Require distinct constructions.
                n=len(found[t.target,style,text])
                if n!=count:
                    reason="vector reborrow" if reborrow or holding else "repeated vector input"
                    d.flag(t.m,reason,[body,n,count],style)
                elif reborrow or holding:
                    d.stats["verified vector reborrow"]+=count
