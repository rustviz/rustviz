"""Explicit borrowing and coercions on the path to an actual parameter."""
import re
from rv3_arguments import sole, operator
from rv3_borrows import issue_store, mut_required, edge_matches, macro_call
from rv3_calls import call
from rv3_contact import access_name, anchors, on_site, qualifier, column, indefinite, ref_kind
from rv3_observe import only, quote, LEND
from rv3_results import parameter
from rv3_tests import ends_at_branch


def receiver_chain(b,i,j):
    """Follow only linear SSA references, with a unique, reaching def.

    An explicit &x can be used to build an adjusted receiver *or* a
    different argument. No unproven assumption that this is slot one.
    Exclude explicit Deref::deref calls and calls with other operands.
    """
    seq = [i,j]
    derefs = []
    while True:
        prev = b.events[j]["place"]["local"]
        n = sole(b,j)
        if n is None or n in seq:
            return
        e = b.events[n]
        seq.append(n)
        if e["k"] in LEND:
            if e["place"]["projection"]!=["deref"] or not b.v[prev]["ref"]:
                return
            j = issue_store(b,n)
            if j is None or j in seq or e["store"]["projection"]:
                return
            if e["kind"]!="Shared" and b.v[prev]["immutable_ref"]:
                return
            seq.append(j)
            continue
        if e["place"]["projection"] or b.definition(n)!=j:
            return
        c = call(b,n)
        slot = e["ordinal"]
        if not c or not slot or c.args.get(slot)!=n:
            return
        if (c.block.get("call_source")=="OverloadedOperator" and c.block.get("method")
                and c.block["callee"] in ("std::ops::Deref::deref","std::ops::DerefMut::deref_mut")
                and slot==1 and len(c.block["arguments"])==1):
            if c.result in seq or not b.v[b.events[c.result]["place"]["local"]]["ref"]:
                return
            j = c.result
            derefs.append(j)
            seq.append(j)
            continue
        # Require the method argument and all the compiler adjustments
        # to denote exactly this source expression.
        span = b.site(i)["span"]
        if c.block["arguments"][slot-1]["span"]!=span:
            return
        if c.written:
            if not c.argument(slot-1) or list(c.argument(slot-1)[:2])!=span:
                return
        elif not operator(b,c) and not (slot==1 and c.block.get("lang")=="IntoIterator"
                                        and "Desugaring(ForLoop)" in c.site["lowering"]):
            return
        if any(b.site(k)["span"]!=span for k in seq if b.events[k]["k"] in LEND):
            return
        return c,slot,seq,derefs


def fresh(b,i,label,c,slot,seq,coerced):
    """A borrow of a local followed by &*tmp. Require the receiving
    slot, including any adjustment to &str before the addition."""
    e=b.events[i]
    p=e["place"]
    if (not all(isinstance(k,dict) and "field" in k for k in p["projection"])
            or e["kind"]!="Shared" or b.v[p["local"]]["ref"]
            or not b.root(p["local"]) or len(seq)<5):
        return
    again=b.events[seq[2]]
    if (again["k"]!="Borrow" or again["kind"]!="Shared" or
            again["place"]!=dict(local=e["store"]["local"],projection=["deref"])):
        return
    def intro(dest):
        return (quote("Rust borrows "+label+" immutably, then reborrows it for "+dest+"."),
                "[Ii]"+quote("mmutable borrow of "+label+", then reborrow for "+dest+"."))
    if not coerced and len(seq)==5 and (c.written or
            (operator(b,c)=="&" and c.block["callee"]=="std::ops::BitAnd::bitand")):
        arg=parameter(c,slot)
        for fn in c.names():
            yield intro(arg+" in "+fn if arg else fn)
    elif (len(seq)==9 and coerced==[seq[5]]
            and b.events[seq[5]]["callee"]=="std::ops::Deref::deref"
            and (p["projection"] or b.v[p["local"]]["ty"]=="std::string::String")
            and all(re.fullmatch(r"&'\?\d+ std::string::String",b.events[seq[k]]["type"]) for k in (1,3,4))
            and all(b.events[seq[k]]["type"].endswith(" str") for k in (5,7,8))
            and b.events[seq[6]]["k"]=="Borrow" and b.events[seq[6]]["kind"]=="Shared"):
        a,z=intro("the conversion")
        if slot==2 and operator(b,c)=="+":
            yield ([a,quote("+ receives a reborrow of "+label+"’s contents as &str.")],
                   [z,quote("Reborrow of "+label+"’s contents as &str for +.")])
        elif c.written:
            for fn in c.names():
                yield ([a,quote(fn+" reborrows the str reached through "+label+" immutably.")],
                       [z,quote("Immutable reborrow of the str reached through "+label+" for "+fn+".")])


def fresh_sites(d,m,sentence):
    """A repeated borrow + reborrow on the same row needs distinct
    issuances *and* distinct calls, with both clauses on this hover."""
    from rv3_observe import Body, pointer_targets, only
    t=only(x for x in pointer_targets(d) if x.m.id==m.id and x.m.words==m.words)
    if not t or not m.binding:
        return set()
    b=Body(d,d.bodies[m.binding.body],[t])
    sites=set()
    consumers=set()
    for i in b.kind["Borrow"]:
        if not on_site(b,i,m) or not (name:=access_name(b,i,m)):
            continue
        j=issue_store(b,i)
        path=receiver_chain(b,i,j) if j is not None else None
        if not path:
            continue
        for a,z in fresh(b,i,name,*path):
            if not isinstance(a,str):
                continue
            hit=t.match(a,z,context=qualifier(b,i))
            if hit and "".join(t.words[0][hit[1][0]]).removesuffix(".")==sentence:
                sites.add(tuple(b.events[i]["at"]))
                consumers.add(path[0].result)
    return sites if len(sites)==len(consumers) else set()


def starts(b,i,t,label,c,slot,seq,coerced,returns):
    q = b.events[i]
    place = q["place"]
    shared = q["kind"]=="Shared"
    if not shared and q["kind"]!="Mut { kind: Default }":
        return
    kind = "immutable" if shared else "mutable"
    need = not shared and mut_required(b,t.m,place)
    reason = " (requires mut on "+t.m.column+")" if need else ""
    context = qualifier(b,i)
    for a,z in fresh(b,i,label,c,slot,seq,coerced):
        hit=t.match(a,z,context=context)
        if hit:
            return hit,False
    if not c.written and c.block.get("lang")=="IntoIterator":
        ref = indefinite(b.v[q["store"]["local"]])
        return t.match("[Rr]ust takes "+quote(ref+" to "+label+" for this loop’s iterator"+reason+"."),
                       "[Ii]teration borrows "+quote(label+" ("+kind+(", requires mut on "+t.m.column if need else "")+")."),
                       context=context),False
    arg = parameter(c,slot)
    written = b.source(i,"span")
    for fn in c.names():
        acts = []
        if place["projection"]==["deref"] and shared and arg:
            dest = arg+" in "+fn
            acts.append((dest+" receives an immutable reborrow of "+label,
                         "Immutable reborrow of "+label+" for "+dest))
        if (shared and written.startswith("&") and
                any(b.events[k]["k"]=="Borrow" and b.events[k]["kind"]=="Shared" for k in seq[1:])):
            if arg:
                acts.append((fn+" reborrows "+written+" immutably for "+arg,
                             "Immutable reborrow of "+written+" for "+arg+" in "+fn))
            acts.append((fn+" reborrows "+written+" immutably",
                         "Immutable reborrow of "+written+" for "+fn))
        if coerced and shared:
            if arg:
                acts.append((fn+" borrows "+label+" immutably as "+arg,
                             "Immutable borrow of "+label+" for "+arg+" in "+fn))
                acts.append(("The call borrows "+label+" immutably to supply a reference for "+arg+" in "+fn,
                             "The call borrows "+label+" immutably for "+arg+" in "+fn))
            if any(b.events[x]["type"].endswith(" str") for x in coerced) and written.startswith("&"):
                pair = (["Rust reborrows "+written+" immutably for the conversion.",
                         fn+" reborrows the str reached through "+label+" immutably."],
                        ["Immutable reborrow of "+written+" for the conversion.",
                         "Immutable reborrow of the str reached through "+label+" for "+fn+"."])
                hit = t.match(*([quote(x) for x in side] for side in pair),context=context)
                if hit:
                    return hit,False
        if (coerced and not shared and c.block["callee"]=="core::slice::<impl [T]>::iter_mut"
                and any(b.events[x]["callee"]=="std::ops::DerefMut::deref_mut" for x in coerced)):
            acts.append((fn+" borrows "+label+" mutably","Mutable borrow of "+label+" for "+fn))
        acts.append((fn+" borrows "+label+(" immutably" if shared else " mutably")+reason,
                     kind.title()+" borrow of "+label+" for "+fn+reason))
        for a,z in acts:
            for short in (z,z[0].lower()+z[1:]):
                if returns:
                    hit = t.match(quote(a+" until the call returns."),quote(short+" until return."),context=context)
                    if hit:
                        return hit,True
                hit = t.match(quote(a+"."),quote(short+"."),context=context)
                if hit:
                    return hit,False


def as_input(b,i,j,ends):
    q = b.events[i]
    trace = receiver_chain(b,i,j)
    if not trace:
        return
    c,slot,seq,coerced = trace
    ret = b.events[c.result]
    until = only(n for n in ends if b.events[n]["at"]==ret["at"] and
                 b.events[n]["successor"]==ret["successor"])
    for t in b.participants[q["place"]["local"]]:
        if t.m.role not in ("dot","call") or not on_site(b,i,t.m):
            continue
        src = access_name(b,i,t.m)
        if not src:
            continue
        claim = starts(b,i,t,src,c,slot,seq,coerced,until is not None)
        if claim and claim[0]:
            hit,duration = claim
            b.record(seq,[hit],"reference adjusted for argument "+str(slot))
            if duration:
                b.record([until],[hit],"borrow until call returns")
            return


def named(b,i,j):
    e = b.events[i]
    dest = e["store"]["local"]
    var = b.v[dest]
    kind = ref_kind(var)
    if not kind or (kind=="immutable")!=(e["kind"]=="Shared") or e["store"]["projection"]:
        return
    for t in b.overlays[1,dest]:
        if t.m.role!="arrow" or not on_site(b,i,t.m):
            continue
        src = access_name(b,i,t.m,0)
        name = column(b,dest,t.m,1)
        if not name or not src:
            continue
        for u in b.participants[e["place"]["local"]]:
            if (u.m.handle!=t.m.endpoints[0] or u.m.role!="dot" or
                    not on_site(b,i,u.m) or access_name(b,i,u.m)!=src):
                continue
            need = kind=="mutable" and mut_required(b,u.m,e["place"])
            reason = "requires mut on "+u.m.column
            full = name+" receives "+indefinite(var)+" to "+src+(" ("+reason+")" if need else "")+"."
            brief = src+" borrowed for "+name+" ("+kind+(", "+reason if need else "")+")."
            hit = u.match(quote(full),quote(brief),context=qualifier(b,i))
            path = t.match(quote(full),quote(brief),context=qualifier(b,i))
            if hit and path:
                b.record([i,j],[hit,path],"borrow creates named reference")
                return


def end_phrases(b,n):
    end = b.events[n]
    block,index = end["at"]
    if end["successor"]==[block,index+1]:
        yield "here",""
        return
    c = call(b,n)
    if not c or b.events[c.result]["successor"]!=end["successor"]:
        return
    mac = macro_call(b,n)
    if mac:
        caller = {"println":"std::io::_print","print":"std::io::_print","format":"std::fmt::format",
                  "eprintln":"std::io::_eprint","eprint":"std::io::_eprint"}
        if caller.get(mac[1])==c.block["callee"]:
            yield "when the call in "+mac[1]+"! returns"," on return in "+mac[1]+"!"
    if operator(b,c) in ("==","!=",">",">=","<","<="):
        comp = b.source(n,"span")
        yield "when the comparison "+comp+" finishes"," after the comparison "+comp
    if operator(b,c)=="+":
        yield "when the addition finishes"," after the addition"
        return
    for fn in c.names():
        yield "when "+fn+" returns"," on return from "+fn


def endpoint(b,i,n,related):
    q = b.events[i]
    end = b.events[n]
    kind = "immutable" if q["kind"]=="Shared" else "mutable"
    l = q["place"]["local"]
    for t in b.participants[l]:
        if t.m.role!="dot":
            continue
        # A stroke into a drawn arm at its pattern cannot describe
        # an ordinary statement end outside that arm. Some bindings
        # are by reference and have no payload move to follow.
        stroke = b.d.stroke_lanes.get(t.m.id)
        if stroke and stroke != t.m.lane:
            leg = b.d.legs.get((b.owner, stroke.split("/")[-1]))
            x, y = b.site(n)["span"]
            # A call inside a guard can lie on the arm's incoming
            # stroke. Dropping the lane cannot make it unconditional.
            if (leg and leg[-1] == "match" and
                    any(h[4] == b.owner and h[7:11] == leg[8:12]
                        and h[0] <= x < y <= h[1] for h in b.d.hir["guard"])):
                continue
            if (leg and leg[-1] in ("if", "match") and leg[2] == t.m.line
                    and leg[8] <= x < y <= leg[9]
                    and any(u[4] == b.owner and x <= u[0] < u[1] <= y for u in b.d.hir["definition"])
                    and (leg[-1] == "match" or any(
                        test[4] == b.owner and leg[8] <= test[0] < test[1] <= leg[9]
                        and test[6] <= x < y <= test[7] for test in b.d.hir["test"]))):
                continue
        if not on_site(b,n,t.m):
            c = call(b,n)
            if (not c or not c.written or t.m.lane or t.m.line!=c.written[3]
                    or t.m.line==c.written[2]):
                continue
        src = access_name(b,i,t.m)
        if not src:
            continue
        for tail,terse in end_phrases(b,n):
            for desc in related:
                stem = "[Tt]he "+kind+" borrow of "+quote(src+desc+" ends")
                last = t.match(stem+quote(" "+tail+"."),stem+quote(terse+"."),context=qualifier(b,n))
                if last:
                    b.record([n],[last],"borrow ends at exact NLL edge",
                         rows={t.m.line:"call completion"})
                    return


def lending(b):
    by_issue = {}
    for n in b.kind["LoanEnd"]:
        if not b.rows[n]["rule"]:
            by_issue.setdefault(b.events[n]["loan"],[]).append(n)
    for i in b.kind["Borrow"]+b.kind["Reservation"]:
        q = b.events[i]
        if b.rows[i]["rule"] or not b.root(q["place"]["local"]):
            continue
        j = issue_store(b,i)
        if j is None:
            continue
        ends = [n for n in by_issue.get(q["loan"],()) if edge_matches(b,i,n)]
        dest = q["store"]["local"]
        if not b.reasons[i] and q["k"]=="Borrow":
            if b.root(dest):
                named(b,i,j)
            elif b.scratch(dest):
                as_input(b,i,j,ends)
        if q["loan"] is None:
            continue
        for n in ends:
            if b.reasons[n]:
                continue
            related = []
            if not q["store"]["projection"] and b.root(dest):
                related.extend(" created for "+label for label in sorted({name for t,name in anchors(b,dest)}))
            if not any(m!=n and b.events[m]["at"]==b.events[n]["at"] and b.events[m]["place"]==q["place"]
                       and b.events[m]["successor"]==b.events[n]["successor"] for m in b.kind["LoanEnd"]):
                related.append("")
            endpoint(b,i,n,related)
            if not b.reasons[n]:
                ends_at_branch(b,n,i)
