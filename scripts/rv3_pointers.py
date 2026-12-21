"""References used to form the raw arguments of ptr::eq.

Observe the written argument independently of the loan. A named reference
can have a different origin at this point. A simultaneous NLL exit is not
proof of the identity of the pointer's target.
"""
import re
from rv3_borrows import issue_store, edge_matches
from rv3_calls import call
from rv3_contact import access_name, anchors, on_site, qualifier, resolved_use
from rv3_observe import Body, only, pointer_targets, quote
from rv3_paths import written_row


def normal(ty):
    return re.sub(r"'[?]\d+\s*", "", ty)


def raw_argument(b,i):
    e=b.events[i]
    p=e["place"]
    src=e.get("input")
    if e["op"]!="RawPtr" or not src or src["projection"]!=["deref"] or p["projection"]:
        return
    l=p["local"]
    v=b.v[src["local"]]
    if (not b.scratch(l) or not v["immutable_ref"] or not v["ref"]
            or not v["ty"].startswith("&") or b.v[l]["ty"]!="*const "+v["ty"][1:]
            or normal(e["type"])!=b.v[l]["ty"]):
        return
    j=only(b.users[l])
    if j is None or b.definition(j)!=i:
        return
    movement=b.events[j]
    if (movement["k"]!="Move" or movement["op"]!="Call" or not movement["copy_type"]
            or len(movement["move_out"])!=1 or movement["type"]!=e["type"]
            or movement["at"][0]!=e["at"][0] or movement["at"][1]<=e["at"][1]):
        return
    c=call(b,j)
    slot=movement["ordinal"]
    if (not c or not c.written or c.written[-1]!="call" or c.written[-2]!=2
            or c.block.get("callee") not in ("std::ptr::eq","core::ptr::eq")
            or c.block.get("call_source")!="Normal" or c.target() not in c.names()
            or slot not in (1,2) or c.args.get(slot)!=j or c.written[2]!=c.written[3]):
        return
    a=c.argument(slot-1)
    if (not a or list(a[:2])!=b.site(i)["span"]
            or c.block["arguments"][slot-1]["span"]!=list(a[:2])
            or b.site(i)["macros"] or c.site["macros"]):
        return
    word="first" if slot==1 else "second"
    return c,j,src["local"],word,c.target()


def created_for(b,assign,end):
    """An original holder may be one tuple component, later copied out."""
    from rv3_receipts import inputs
    l=b.events[assign]["place"]["local"]
    if b.root(l):
        return b.root(l),[]
    sent=only(b.users[l])
    if sent is not None and b.events[sent].get("op")=="Aggregate" and b.definition(sent)==assign:
        item=b.events[sent]
        root=only(b.peers(item["at"],"Assignment"))
        if root is not None:
            r=b.events[root]
            components=inputs(b,root)
            name=b.root(r["place"]["local"])
            if (components and components.get(item["ordinal"])==sent and item["k"]=="Move"
                    and item.get("move_out") and name and not r["place"]["projection"]
                    and r["aggregate"]["kind"]=="tuple" and b.reaches(root,end)):
                return name+"."+str(item["ordinal"]),[sent,root]
    return None,[]


def displayed(b,n,events):
    l=b.events[n]["place"]["local"]
    for t in [*b.participants[l],*b.overlays[1,l]]:
        m=t.m
        if m.role not in ("dot","call","arrow") or not all(on_site(b,j,m) for j in events):
            continue
        name=access_name(b,n,m,1 if m.role=="arrow" else None)
        if name:
            yield t,name


def at_address(b,i):
    for n in b.peers(b.events[i]["at"],"LoanEnd"):
        end=b.events[n]
        if end["loan"] is None:
            continue
        k=only(j for j in b.kind["Borrow"] if b.events[j]["loan"]==end["loan"])
        if k is None or b.events[k]["kind"]!="Shared" or not edge_matches(b,k,n):
            continue
        assign=issue_store(b,k)
        if assign is not None:
            yield n,k,assign


def held(b,i,slot,c,j,word,fn):
    """This direct use and each loan end have different proof obligations."""
    name=b.root(slot)
    if not name or not resolved_use(b,slot,b.site(i)["span"],True):
        return
    limit=only(b.peers(b.events[i]["at"],"ReferenceLastUse",dict(local=slot,projection=[])))
    dest="the "+word+" raw pointer for "+fn+"."
    if limit is not None and not b.events[limit]["also_defines"] and not b.v[slot]["guard_ref"]:
        # The raw-argument wording also states a last direct use. It needs
        # the same declaration and operand evidence as a standalone use.
        from rv3_link_o_inputs import token, direct
        for t,subject in anchors(b,slot,("dot","call")):
            m=t.m
            if (not on_site(b,i,m) or not on_site(b,j,m) or subject!=name
                    or m.end!=m.line or m.endpoints!=(m.handle,None)
                    or not (u:=token(b,limit,m)) or direct(b,limit,i,u)!=[i]):
                continue
            for designator in ["the current reference in "+name,name,"the reference in "+name]:
                hit=t.match("[Tt]he last direct use of "+quote(designator+" forms "+dest),
                            "[Ll]ast direct use of "+quote(designator+" for "+dest),context=qualifier(b,i))
                if hit:
                    b.record([i,limit,j],[hit],"last direct use to form raw argument",via=[c.result])
                    break
    for n,k,store in at_address(b,i):
        initial,path=created_for(b,store,n)
        why=" created for "+initial if initial else ""
        for t,subject in displayed(b,n,[n,i,j]):
            if t.m.role=="arrow" and t.m.endpoints[0] and b.binding(t.m,t.m.endpoints[0]):
                # The arrow can start at an earlier holder. The
                # address itself still has to come from the written input.
                if b.binding(t.m,t.m.endpoints[0]).body!=b.body:
                    continue
            title="[Tt]he immutable borrow of "+quote(subject+why+" ends ")
            hit=t.match(title+quote(f"as Rust uses {name} to form {dest}"),
                        title+quote(f"at the {word} raw pointer from {name} for {fn}."),context=qualifier(b,n))
            if hit:
                b.record([n],[hit],"NLL end as named reference provides pointer",via=[k,store,*path,i,j,c.result],
                         related=[slot])


def longer(b,c,t,k,subject):
    location=b.events[c.result]
    place=b.events[k]["place"]
    for n in b.peers(location["at"],"LoanEnd",place):
        end=b.events[n]
        if (end["loan"] is None or end["loan"]==b.events[k]["loan"]
                or end["successor"]!=location["successor"] or not on_site(b,n,t.m)):
            continue
        old=only(i for i in b.kind["Borrow"] if b.events[i]["loan"]==end["loan"])
        if old is None or b.events[old]["kind"]!="Shared" or not edge_matches(b,old,n):
            continue
        store=issue_store(b,old)
        if store is None or b.root(b.events[store]["place"]["local"]):
            continue
        row=written_row(b,old)
        label=only(x for x,y in b.d.physical.items() if y==row)
        if label is None or row>=t.m.line:
            continue
        head="[Tt]he immutable borrow of "+quote(subject+f" from L{label} ends ")
        hit=t.match(head+quote(f"when {c.function} returns."),head+quote(f"on return from {c.function}."),
                    context=qualifier(b,n))
        if hit:
            b.record([n],[hit],"earlier borrow ends on pointer comparison return",via=[old,store,k,c.result])


def immediate(b,i,slot,c,j,word,fn):
    e=b.events[i]
    span=b.site(i)["span"]
    if not any(a[4]==b.owner and list(a[:2])==span for a in b.d.hir["address"]):
        return
    for n,k,assign in at_address(b,i):
        start=b.events[k]
        source=start["place"]
        if (start["store"]!={"local":slot,"projection":[]} or only(b.defs[slot])!=assign
                or start["at"]!=[e["at"][0],e["at"][1]-1] or not b.reaches(assign,i)
                or b.site(k)["span"]!=span or not resolved_use(b,source["local"],span,False)):
            continue
        ids=[k,assign,i,n,j]
        a,z=c.site["span"]
        labels=[fn,b.d.source[a:z].decode()]
        for t,subject in displayed(b,k,ids):
            for label in labels:
                dest=f"the {word} raw pointer for {label}"
                long=quote(f"Rust borrows {subject} immutably until it forms {dest}.")
                short=quote(f"{subject} borrowed immutably until {dest} is ready.")
                hit=t.match(long,short,context=qualifier(b,n))
                refs=[hit]
                if not hit:
                    head="[Tt]he immutable borrow of "+quote(subject+" ends ")
                    hit=t.match(head+quote(f"as Rust forms {dest}."),head+quote(f"at {dest}."),context=qualifier(b,n))
                    begin=t.match("[Tt]he immutable borrow of "+quote(subject+" starts here."),
                                  quote(subject+" borrowed (immutable)."),context=qualifier(b,k))
                    if not hit or not begin:
                        continue
                    refs=[begin,hit]
                b.record(ids,refs,"borrow ends at formation of raw argument",via=[c.result])
                longer(b,c,t,k,subject)
                break


def pointers(b):
    for i in b.kind["Assignment"]:
        arg=raw_argument(b,i)
        if arg:
            c,j,l,word,fn=arg
            if b.scratch(l):
                immediate(b,i,l,c,j,word,fn)
            else:
                held(b,i,l,c,j,word,fn)

    from rv3_pointer_calls import additional
    additional(b)
    from rv3_pointer_receipts import stored
    stored(b)
    from rv3_pointer_functions import functions
    functions(b)
    from rv3_pointer_members import pointer_members
    pointer_members(b)


def paired_targets(d, targets, mark):
    """Return the two physical routes to a single joined hover."""
    from rv3_closure_moves import coincident
    from rv3_receiver_order import overlay
    key = mark.binding
    if (not key or not mark.handle or not mark.hit or mark.line != mark.end
            or mark.role not in ("dot", "call") or d.chosen.get(mark.handle) != key
            or not key.name or key.name != mark.column or key.name != d.columns.get(mark.handle)
            or mark.endpoints != (mark.handle, None) or key.body not in d.bodies):
        return
    b = Body(d, d.bodies[key.body], targets)
    row = [t for t in b.lines[mark.line] if t.m.handle == mark.handle]
    dot = only(t for t in row if t.m.role == "dot")
    icon = only(t for t in row if t.m.role == "call")
    if not dot or not icon or mark not in (dot.m, icon.m):
        return
    for t in (dot, icon):
        m = t.m
        if (m != d.marks[t.target] or m.binding != key or not m.symbols
                or not m.symbols[0] or m.symbols[0].partition("@")[0] != key.name
                or d.symbol_handles.get(m.symbols[0]) != m.handle
                or m.symbols != (m.id.rsplit("@L", 1)[0], "")):
            return
    if (overlay(b, dot) and coincident(d, icon.m, dot.m)
            and only(n.get("{http://www.w3.org/1999/xlink}href") for n in d.panel.iter()
                     if n.get("data-rv-id") == icon.m.id) == "#functionDot"):
        return dot, icon


def shared_last_use(d, targets, idx, style, k):
    """The same last-use words also follow a shared argument adjustment.

    Prove the two adjacent clauses in both styles on this particular hit.
    A missing, corrupt or pointer-producing first clause must stay visible.
    This diagnostic never contributes a ledger claim.
    """
    from rv3_boundaries import last, related_input
    from rv3_lending import lending
    if style != 0 or k != 1:
        return False
    pair = paired_targets(d, targets, d.marks[idx])
    if not pair:
        return False
    t = only(t for t in pair if t.target == idx)
    if not t:
        return False
    key = t.m.binding
    b = Body(d, d.bodies[key.body], [t])
    j = only(i for i in b.kind["ReferenceLastUse"]
             if b.events[i]["place"] == dict(local=key.local, projection=[])
             and not b.events[i]["also_defines"] and written_row(b, i) == t.m.line)
    if j is None:
        return False
    a = only(related_input(b, j))
    if a is None:
        return False
    borrow = b.events[a]
    if (borrow["k"] != "Borrow" or borrow["kind"] != "Shared"
            or borrow["place"] != dict(local=key.local, projection=["deref"])):
        return False
    last(b, j)
    if not any(j in ids and links == [(idx, [1, 1], [1, 1])]
               and role == "last direct use of current reference"
               for ids, links, role in b.conclusions):
        return False
    lending(b)
    for ids, links, role in b.conclusions:
        if (a in ids and role == "reference adjusted for argument 1"
                and links == [(idx, [0, 1], [0, 1])]):
            events = [b.events[i] for i in ids]
            if (all(e.get("op") not in ("RawPtr", "PointerCoercion") for e in events)
                    and any(e["k"] == "Move" and e.get("op") == "Call"
                            and e["type"].startswith("&") for e in events)):
                return True
    return False


def inspect(d):
    signs=(" raw pointer "," from L", "Rust converts ", " as *const ", " as *mut ", " takes the address of ",
           " without a borrow.", "Raw pointer &raw ", "Rust forms &raw ", "Function pointer to ", "Pointer to ",
           "function pointer to ", "becomes a function pointer", " takes a *", " takes *",
           " as a function pointer for ", "first *const ", "’s last direct use.", "original &", " supplies the second *const ", " from the reborrow &", " gets &raw ", "&raw const *", "&raw mut *")
    if not any(key in w for m in d.marks for w in m.words for key in signs):
        return
    from rv3_words import clauses
    # Count both styles and both halves even when the browser can't
    # reach a target or an overlay can no longer be resolved.
    needle=re.compile(r" raw pointer (?:for|from) |immutable borrow of .+? from L\d+ ends (?:when|on return)"
        r"|Rust converts .+ (?:to (?:a function pointer|this pointer|.+?first \*const |\*(?:const|mut)))"
        r"| as \*(?:mut|const) | takes the address of .+ without borrowing it| takes .+?’s address without a borrow"
        r"|(?:[Rr]aw pointer &raw mut |Rust forms &raw mut )|[Ff]unction pointer to .+ for argument "
        r"|[Oo]riginal &\w+ for .+ still tracked|Rust still tracks .+’s original &\w+"
        r"|[Tt]he reborrow &\w+ supplies the second \*const |[Ss]econd \*const .+ from the reborrow &"
        r"| gets &raw (?:const|mut) \*|&raw (?:const|mut) \*\w+ for "
        r"| becomes a function pointer for argument | takes (?:a )?\*(?:const|mut) .+ (?:as argument 1 and|and) returns (?:a )?\*"
        r"|[Pp]ointer to [\w:]+[.]$| as a function pointer for argument |’s first \*const |[Tt]his is .+?’s last direct use[.]$")
    pending={(i,style,k) for i,m in enumerate(d.marks) for style,words in enumerate(m.words)
             for k,word in enumerate(clauses(words)) if needle.search(word)}
    if not pending:
        return
    targets=list(pointer_targets(d))
    before=len(pending)
    confirmed=set()
    def inspect_body(raw, views, *, repeat=False):
        b=Body(d,raw,views)
        pointers(b)
        for ids,links,role in b.conclusions:
            words=tuple(tuple(tuple(seq[a:a+count]) for seq,(a,count) in
                              zip(b.by_target[idx].words,ranges,strict=True))
                        for idx,*ranges in links)
            claim=(b.body,ids,role,words)
            if repeat and claim not in confirmed:
                continue
            confirmed.add(claim)
            for idx,*ranges in links:
                # The function-item witness is on the capture dot. A
                # coincident call icon repeats exactly that hover, but
                # supplies no second witness for the ledger.
                pair = None
                if not repeat and role == "function item passed inside a diverging closure call":
                    pair = paired_targets(d, targets, d.marks[idx])
                for style,(a,size) in enumerate(ranges):
                    for k in range(a,a+size):
                        pending.discard((idx,style,k))
                        if pair and pair[0].target == idx:
                            pending.discard((pair[1].target,style,k))
    for raw in d.bodies.values():
        inspect_body(raw,targets)
    # A ledger witness may use just one of several hits. Check each
    # other physical route in its own right. Require both a conclusion
    # over the complete drawing and the same operations, clauses and
    # rule independently placed at this particular hit.
    for t in targets:
        if not any(i==t.target for i,_,_ in pending):
            continue
        for raw in d.bodies.values():
            inspect_body(raw,[t],repeat=True)
    d.stats["verified pointer clauses"]+=before-len(pending)
    for h,style,k in sorted(pending):
        if shared_last_use(d, targets, h, style, k):
            d.stats["verified nonpointer last uses"] += 1
            continue
        m=d.marks[h]
        d.stats["!raw argument"]+=1
        d.issues.append(dict(file=d.name,issue="raw argument",line=m.line,column=m.id,
                             target=h,style=style,clause=k,words=m.words))
