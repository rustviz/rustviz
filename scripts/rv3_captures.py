"""Resolve closure fields by exact debug places, DefIds and outer bindings."""
import re
from rv3_arguments import sole
from rv3_borrows import issue_store, edge_matches, macro_call, mut_required
from rv3_calls import call
from rv3_contact import column, on_site, qualifier, indefinite
from rv3_destruction import single_runtime
from rv3_observe import only, quote, READS
from rv3_paths import outcomes
from rv3_receipts import inputs
from rv3_transfers import using, noncopy, consequence
from rv3_writes import checked


def closure_at(event):
    agg = event.get("aggregate")
    return agg and agg["kind"]=="closure" and agg["owner"]


def field_binding(d,body,field,parent):
    """Join the field's VarDebugInfo back to a binding in the creator."""
    var = body["vars"][1]
    if body["kind"]!="Closure" or not var["arg"]:
        return
    names = []
    for n in var.get("names",()):
        if n["place"]["local"]!=1:
            continue
        path = n["place"]["projection"]
        base = (["deref"] if var["ref"] else [])+[dict(field=field)]
        if path not in (base,base+["deref"]):
            continue
        bind = d.by_definition.get((parent,*n["source"]["callsite"]))
        if bind and bind.name==n["name"]:
            names.append((bind,n["place"],path!=base))
    return only(names)


def forwarded(b,closure):
    sent = sole(b,closure,READS)
    if sent is None or b.definition(sent)!=closure:
        return
    c = call(b,sent)
    n = b.events[sent]["ordinal"]
    if (c and c.args.get(n)==sent and c.argument(n-1)
            and list(c.argument(n-1)[:2])==b.site(closure)["span"]
            and c.block["arguments"][n-1]["span"]==b.site(closure)["span"]):
        return c,sent


def capture(b,closure,read,key):
    bind,_,by_ref = key
    slot = b.events[closure]["place"]["local"]
    part = b.events[read]
    reached = forwarded(b,closure)
    if by_ref:
        init = b.definition(read)
        if init is None:
            return
        borrow = only(j for j in b.peers(b.events[init]["at"],"Borrow") if issue_store(b,j)==init)
        if (borrow is None or b.events[borrow]["place"]!=dict(local=bind.local,projection=[])
                or b.events[borrow]["kind"] not in ("Shared","Mut { kind: Default }")):
            return
        v = b.v[part["place"]["local"]]
        if not v["ref"] or v["immutable_ref"]!=(b.events[borrow]["kind"]=="Shared"):
            return
        if reached:
            c,arg = reached
            for t in b.participants[bind.local]:
                if t.m.binding!=bind or t.m.role!="dot" or not on_site(b,closure,t.m):
                    continue
                name = column(b,bind.local,t.m)
                if not name:
                    continue
                mode = " immutably" if v["immutable_ref"] else " mutably"
                req = not v["immutable_ref"] and mut_required(b,t.m,b.events[borrow]["place"])
                tail = " (requires mut on "+name+")." if req else "."
                for fn in c.names():
                    hit = t.match(quote("The closure borrows "+name+mode+" and is passed to "+fn+tail),
                                  quote(fn+" receives a closure that borrows "+name+mode+tail),
                                  context=qualifier(b,closure))
                    if hit:
                        b.record([borrow,init,read,closure,arg],[hit],"borrow captured by closure argument")
                        return
        else:
            for t in b.overlays[0,bind.local]:
                if t.m.role!="arrow" or not on_site(b,closure,t.m) or b.binding(t.m,t.m.endpoints[0])!=bind:
                    continue
                name = column(b,bind.local,t.m,0)
                to = column(b,slot,t.m,1)
                if not name or not to:
                    continue
                lead = to+" captures "+indefinite(v)+" to "+name+"."
                receipt = t.match(quote("The closure in "+lead),quote(lead),context=qualifier(b,closure))
                if receipt:
                    b.record([borrow,init,read],[receipt],"capture by reference")
                    return
    elif noncopy(part) and part["place"]==dict(local=bind.local,projection=[]):
        for t in b.overlays[0,bind.local]:
            if t.m.role!="arrow" or not on_site(b,closure,t.m) or b.binding(t.m,t.m.endpoints[0])!=bind:
                continue
            name = column(b,bind.local,t.m,0)
            if not name:
                continue
            indices = [read]
            if reached:
                c,arg = reached
                if t.m.endpoints[1] or c.block["callee"]!="std::thread::spawn":
                    continue
                what = "the closure passed to spawn, which requires a 'static closure"
                indices.extend((closure,arg))
            else:
                dest = column(b,slot,t.m,1)
                if not dest:
                    continue
                what = "the closure in "+dest
            words = quote("Move from "+name+" to "+what+".")
            receipt = t.match(words,words,context=qualifier(b,closure))
            effect = consequence(b,read,name,what,t.m.line)
            if receipt and effect:
                b.record(indices,[receipt,effect],"capture moves outer value")
                return


def inside(m,seq,k,width):
    return all(p=="Inside the closure, " for p,s in seq[k:k+width])


def in_body(b,field,key):
    bind,place,by_ref = key
    for t in b.target:
        m = t.m
        if (m.role!="dot" or m.binding!=bind or b.d.chosen.get(m.handle)!=bind
                or m.column!=b.d.columns.get(m.handle)
                or not re.fullmatch(quote(bind.name)+r"[₀-₉]*",m.column)):
            continue
        name = m.column
        def observe(a,z):
            return t.match(quote(a),quote(z),context=inside)
        receiver = b.v[1]
        for i in b.kind["Borrow"]:
            q = b.events[i]
            mac = macro_call(b,i)
            j = issue_store(b,i)
            if (q["place"]!=place or q["kind"]!="Shared" or not mac or mac[1]!="println"
                    or b.d.stroke_lanes.get(m.id, "") != m.lane
                    or not on_site(b,i,m) or j is None
                    or not any("FormatLiteral" in k for k in b.site(i)["lowering"])):
                continue
            term = "println! borrows the captured "+name+" immutably"
            hit = observe(term+" for formatting.",term+".")
            if not hit:
                continue
            b.record([i,j],[hit],"formatting borrow of capture",
                         capture=bind)
            for n in b.kind["LoanEnd"]:
                if (not edge_matches(b,i,n) or macro_call(b,n)!=mac or not on_site(b,n,m)):
                    continue
                c = call(b,n)
                if not c or c.block["callee"]!="std::io::_print" or b.events[c.result]["successor"]!=b.events[n]["successor"]:
                    continue
                term = "the immutable borrow of the captured "+name+" ends"
                ending = observe(term+" when the call in println! returns.",term+" on return in println!.")
                if ending:
                    b.record([n],[hit,ending],"end of formatting borrow of capture",
                         capture=bind)
        if by_ref and receiver["ref"] and not receiver["immutable_ref"]:
            for i in b.kind["ReferentWrite"]:
                e = b.events[i]
                if e["place"]!=place or not on_site(b,i,m):
                    continue
                store = only(b.peers(e["at"],"Assignment",place))
                if store is None:
                    continue
                hit = observe("the FnMut closure writes to "+name+" through its captured mutable reference.",
                              name+" is written through the FnMut closure’s mutable capture.")
                if hit:
                    b.record([i,store],[hit],"write through mutable capture",
                         capture=bind,via=(checked(b,store),))
                else:
                    from rv3_link_capture_writes import direct
                    receipt = direct(b, store, t, bind)
                    if receipt and receipt[0] == (store, i) and receipt[3] == name:
                        b.record([i,store],[receipt[1]],"write through mutable capture",
                                 capture=bind,via=receipt[2])
        if by_ref or receiver["ref"]:
            continue
        for i in b.defs[0]:
            n = using(b,i)
            if (n is None or b.events[n]["place"]!=place or not noncopy(b.events[n])
                    or b.d.stroke_lanes.get(m.id, "") != m.lane
                    or outcomes(b, b.events[i]["at"][0])
                    or b.events[i]["place"]["projection"] or not on_site(b,i,m)):
                continue
            term = "move from the captured "+name+" to the return value."
            hit = observe(term,term)
            if hit:
                b.record([i,n],[hit],"return from owned capture",
                         capture=bind)
        for i in b.kind["DropSite"]:
            if (b.events[i]["place"]!=dict(local=1,projection=[]) or receiver.get("drop_fields")!=[field]
                    or not on_site(b,i,m)):
                continue
            run = single_runtime(b,i)
            if run is None:
                continue
            hit = observe("Rust drops the captured "+name+" as part of the closure.",
                          "the captured "+name+" dropped with the closure.")
            if hit:
                b.record([i,run],[hit],"closure destructor with one owned capture",
                         capture=bind)


def captures(b):
    for i in b.kind["Assignment"]:
        child = closure_at(b.events[i])
        if child and child in b.d.bodies:
            for field,read in (inputs(b,i) or {}).items():
                key = field_binding(b.d,b.d.bodies[child],field,b.body)
                if key:
                    capture(b,i,read,key)
    if b.raw["kind"]=="Closure":
        container = only((key,e) for key,raw in b.d.bodies.items() for e in raw["events"]
                         if closure_at(e)==b.body)
        if container:
            parent,e = container
            for field in range(e["aggregate"]["arity"]):
                key = field_binding(b.d,b.raw,field,parent)
                if key:
                    in_body(b,field,key)
