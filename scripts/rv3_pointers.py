"""References used to form the raw arguments of ptr::eq.

Observe the written argument independently of the loan. A named reference
can have a different origin at this point. A simultaneous NLL exit is not
proof of the identity of the pointer's target.
"""
import re
from rv3_borrows import issue_store, edge_matches
from rv3_calls import call
from rv3_contact import access_name, anchors, on_site, qualifier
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


def uses(b,l,span,exact):
    names=[m for m in b.v[l].get("names",()) if not m["place"]["projection"]]
    if len(names)!=1:
        return False
    start,stop=span
    a,z=names[0]["source"]["span"]
    # The debug variable covers "mut first" while HIR resolves a
    # use to the identifier itself. Check the binding token too.
    sites={(r[5],r[6]) for r in b.d.hir["use"] if r[4]==b.owner and r[-1]==names[0]["name"]
           and a<=r[5]<r[6]<=z and (list(r[:2])==span if exact else start<=r[0]<r[1]<=stop)}
    return len(sites)==1 and any(v.body==b.body and v.local==l and (v.start,v.stop) in sites
                                for v in b.addressed.values())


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
    if not name or not uses(b,slot,b.site(i)["span"],True):
        return
    limit=only(b.peers(b.events[i]["at"],"ReferenceLastUse",dict(local=slot,projection=[])))
    dest="the "+word+" raw pointer for "+fn+"."
    if limit is not None:
        for t,subject in anchors(b,slot,("dot","call")):
            if not on_site(b,i,t.m) or not on_site(b,j,t.m) or subject!=name:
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
                or b.site(k)["span"]!=span or not uses(b,source["local"],span,False)):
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


def inspect(d):
    if not any(" raw pointer " in w or " from L" in w for m in d.marks for w in m.words):
        return
    from rv3_words import clauses
    # Count both styles and both halves even when the browser can't
    # reach a target or an overlay can no longer be resolved.
    needle=re.compile(r" raw pointer (?:for|from) |immutable borrow of .+? from L\d+ ends (?:when|on return)")
    pending={(i,style,k) for i,m in enumerate(d.marks) for style,words in enumerate(m.words)
             if needle.search(words) for k,word in enumerate(clauses(words)) if needle.search(word)}
    if not pending:
        return
    targets=list(pointer_targets(d))
    before=len(pending)
    for raw in d.bodies.values():
        b=Body(d,raw,targets)
        pointers(b)
        for _,links,_ in b.conclusions:
            for idx,*ranges in links:
                for style,(a,size) in enumerate(ranges):
                    for k in range(a,a+size):
                        pending.discard((idx,style,k))
    d.stats["verified pointer clauses"]+=before-len(pending)
    for h,style,k in sorted(pending):
        m=d.marks[h]
        d.stats["!raw argument"]+=1
        d.issues.append(dict(file=d.name,issue="raw argument",line=m.line,column=m.id,
                             target=h,style=style,clause=k,words=m.words))
