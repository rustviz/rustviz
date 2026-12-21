"""Consumption of temporary call results, with their written receiver or input."""
from rv3_arguments import sole, targets
from rv3_borrows import issue_store, macro_call
from rv3_calls import call, logo
from rv3_contact import access_name, column, lane, on_site, qualifier
from rv3_observe import READS, LEND, only, quote
from rv3_paths import written_row
from rv3_results import parameter, result_names
from rv3_transfers import noncopy


def receiver_label(b,c,t):
    if not c.written or c.written[-1]!="method" or not c.argument(0) or 1 not in c.args:
        return
    span = c.argument(0)[:2]
    if list(span)!=c.block["arguments"][0]["span"]:
        return
    use = only(u for u in b.d.hir["use"] if u[:2]==span and u[4]==b.owner)
    if not use:
        return
    owner = b.d.by_definition.get((b.body,use[5],use[6]))
    if not owner or t.m.role!="dot" or t.m.binding!=owner or str(use[9])!=owner.name:
        return
    label = column(b,owner.local,t.m)
    if not label:
        return
    if b.v[owner.local]["ref"] and b.events[c.args[1]]["type"].startswith("&"):
        return "*"+label
    return label


def borrowed_receiver(b,c,t):
    """Test the first sentence as well as the immediately following result.
    The shared borrow must write the very slot the method consumes."""
    arg=c.args.get(1)
    if arg is None or not c.written or c.written[-1]!="method" or not c.block.get("method"):
        return False
    a=b.definition(arg)
    if a is None or sole(b,a)!=arg:
        return False
    i=only(b.peers(b.events[a]["at"],"Borrow"))
    if i is None or issue_store(b,i)!=a or not t.m.binding:
        return False
    e=b.events[i]
    place=e["place"]
    if (e["kind"]=="Shared" and place["local"]==t.m.binding.local
            and place["projection"] in ([],["deref"])
            and access_name(b,i,t.m)==receiver_label(b,c,t)
            and b.site(i)["span"]==c.block["arguments"][0]["span"]
            and on_site(b,i,t.m)):
        def context(m,seq,k,n):
            # Consecutive operations can each carry the same cue.
            # Prove it independently at the issue and at the call.
            p,q=seq[k][0],seq[k+1][0]
            return (n==2 and (not q or p==q) and qualifier(b,i)(m,seq,k,1)
                    and qualifier(b,c.result)(m,seq,k+bool(q),1))
        return context


def relay(b,c,n):
    j = c.result
    outer = call(b,n)
    e = b.events[n]
    idx = e["ordinal"]
    if not outer or outer.args.get(idx)!=n or not idx or not (noncopy(e) or e["copy_type"]):
        return
    options = list(targets(b,outer,idx,j))
    if not options:
        return
    # For multiline calls use the written method's own token.
    loop = options[0][2]=="loop"
    if loop:
        line = written_row(b,j)
    elif outer.written:
        line = outer.written[8]
    else:
        line = written_row(b,n)
    for t in b.lines[line]:
        if not lane(b,j,t.m):
            continue
        label = receiver_label(b,c,t)
        if label:
            if not on_site(b,j,t.m):
                continue
        elif any(t.m.endpoints) or not logo(c if loop else outer,t.m):
            continue
        for maker in result_names(b,c):
            for name,verb,_ in options:
                context = qualifier(b,j)
                if noncopy(e):
                    hit = t.match("[Tt]he result of "+quote(maker+" moves to "+name+"."),
                                  "[Mm]ove from "+quote(maker+"’s result to "+name+"."),context=context)
                    if label and not hit and verb:
                        desc = maker+"’s result for "+label
                        hit = t.match(quote(verb+" takes ownership of "+desc+"."),
                                      "[Mm]ove from "+quote(desc+" to "+verb+"."),context=context)
                else:
                    hit = t.match("[Tt]he result of "+quote(maker+" goes to "+name+"."),
                                  "[Tt]ransfer of "+quote(maker+"’s result to "+name+"."),context=context)
                    if (label and not hit and verb and idx==1 and outer.written and
                            outer.written[-1]=="method" and outer.block.get("method")
                            and (both:=borrowed_receiver(b,c,t))):
                        step=quote(maker+"’s result goes to "+verb+".")
                        hit=t.match([quote(maker+" borrows "+label+" immutably."),step],
                                    ["[Ii]"+quote("mmutable borrow of "+label+" for "+maker+"."),step],
                                    context=both)
                    if label and not hit and verb:
                        hit = t.match("[Tt]he "+quote(maker+" result for "+label+" goes to "+verb+"."),
                                      "[Tt]ransfer of "+quote(maker+"’s result for "+label+" to "+verb+"."),
                                      context=context)
                if hit:
                    b.record([j,n],[hit],"temporary result reaches argument "+str(idx),
                             unbound="fn",rows={line:"call target token"},
                             related=(t.m.binding.local,) if label else ())
                    return


def drawn(b,c,n):
    i = c.result
    l = b.events[i]["place"]["local"]
    for t in b.overlays[1,l]:
        if (t.m.role!="arrow" or t.m.endpoints[0] or not on_site(b,i,t.m)
                or t.m.endpoints[1] not in b.d.temp_bindings):
            continue
        for fn in result_names(b,c):
            hit = t.match("[Tt]his temporary receives the value returned by "+quote(fn+"."),
                          "[Tt]his temporary holds "+quote(fn+"’s result."),context=qualifier(b,i))
            if hit:
                b.record([i],[hit],"temporary identified by its result arrow")
                return
            if n is None or b.events[n]["k"]!="Borrow" or b.events[n]["kind"]!="Shared":
                continue
            mac = macro_call(b,n)
            if not mac or mac[1] not in ("print","println","format","eprint","eprintln"):
                continue
            label = mac[1]+"!"
            hit = t.match("[Tt]his temporary receives the value returned by "+quote(fn+" for "+label+" to borrow immutably."),
                          quote(label+" borrows "+fn+"’s temporary result immutably."),context=qualifier(b,i))
            if hit:
                b.record([i,n,issue_store(b,n)],[hit],"temporary used for formatting")
                return


def indirect(b,c,n):
    i = c.result
    e = b.events[n]
    k = issue_store(b,n)
    if k is None or e["kind"]!="Shared" or e["store"]["projection"]:
        return
    dest = e["store"]["local"]
    if not e["place"]["projection"]:
        mac = macro_call(b,n)
        if (not mac or mac[1] not in ("print","println","eprint","eprintln","format") or
                not any("FormatLiteral" in x for x in b.site(n)["lowering"])):
            return
        for t in b.lines[written_row(b,i)]:
            if not receiver_label(b,c,t) or not on_site(b,n,t.m):
                continue
            for fn in result_names(b,c):
                text = quote(mac[1]+"! borrows "+fn+"’s result immutably")
                hit = t.match(text+r" for formatting\.",text+r"\.",context=qualifier(b,n))
                if hit:
                    b.record([i,n,k],[hit],"formatting reads exact method result",
                         related=(t.m.binding.local,))
                    return
        return
    if (e["place"]["projection"]!=["deref"] or not b.v[e["place"]["local"]]["immutable_ref"]
            or b.site(i)["span"]!=b.site(n)["span"]):
        return
    if b.root(dest):
        for t in b.overlays[1,dest]:
            if t.m.role!="arrow" or t.m.endpoints[0] or not on_site(b,i,t.m):
                continue
            name = column(b,dest,t.m,1)
            if not name:
                continue
            for fn in result_names(b,c):
                receipt = t.match(quote(name+" gets an immutable reference by reborrowing "+fn+"’s result."),
                                  quote(name+" gets a reborrow of "+fn+"’s result."),context=qualifier(b,i))
                if receipt:
                    b.record([i,n,k],[receipt],"reference binding reborrows method result")
                    return
        return
    arg = sole(b,k,READS)
    if arg is None or b.definition(arg)!=k:
        return
    outer = call(b,arg)
    slot = b.events[arg]["ordinal"]
    if not outer or not outer.argument(slot-1) or list(outer.argument(slot-1)[:2])!=b.site(i)["span"]:
        return
    param = parameter(outer,slot)
    for t in b.lines[written_row(b,i)]:
        src = receiver_label(b,c,t)
        if not src or not on_site(b,i,t.m):
            continue
        for maker in result_names(b,c):
            subject = maker+"’s result"
            for fn in outer.names():
                hit = t.match(quote(fn+" reborrows "+subject+" immutably."),
                              "[Ii]mmutable reborrow of "+quote(subject+" for "+fn+"."),context=qualifier(b,i))
                if not hit and param:
                    place = subject+" for "+src
                    end = param+" in "+fn
                    hit = t.match(quote(end+" receives an immutable reborrow of "+place+"."),
                                  "[Ii]mmutable reborrow of "+quote(place+" for "+end+"."),context=qualifier(b,i))
                if hit:
                    b.record([i,n,k,arg],[hit],"reborrow of result supplied as argument",
                         related=(t.m.binding.local,))
                    return


def chains(b):
    for i in b.kind["CallResult"]:
        p = b.events[i]["place"]
        if b.reasons[i] or p["projection"] or not b.scratch(p["local"]):
            continue
        c = call(b,i)
        if not c:
            continue
        n = sole(b,i)
        if not b.rows[i]["rule"]:
            drawn(b,c,n)
        if n is None:
            continue
        if b.rows[i]["rule"] and b.rows[n]["rule"]:
            continue
        if b.events[n]["k"] in LEND:
            indirect(b,c,n)
        elif b.definition(n)==i and b.events[n].get("op")=="Call":
            relay(b,c,n)
