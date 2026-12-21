"""Observe issuance, use as a reference, and the precise NLL end separately."""
import re
from rv3_contact import access_name, qualifier, on_site
from rv3_inventory import loc
from rv3_observe import only, quote, LEND
from rv3_boundaries import edges


def loan_key(q):
    return q["loan"] if q["loan"] is not None else (tuple(q.get("issue", q["at"])), q["region"])


def issue_store(b, i):
    """Confirm the assignment as well as the identity in BorrowSet."""
    q = b.events[i]
    num = q["loan"]
    if num is not None:
        if not 0 <= num < len(b.raw["loans"]):
            return
        item = b.raw["loans"][num]
        for prop in ("at","place","store","kind","loan"):
            if item[prop] != q[prop]:
                return
    a = only(b.peers(q["at"],"Assignment",q["store"]))
    if a is not None and b.events[a]["op"] == "Ref":
        return a


def erased(ty):
    return re.sub(r"'\?\d+", "'_", re.sub(r"'\?\d+ ", "", ty))


def issued(b,j):
    if b.events[j].get("op")!="Ref":
        return
    i=only(q for q in b.peers(b.events[j]["at"],"Borrow") if issue_store(b,q)==j)
    if i is None:
        return
    ev=b.events[i]
    v=b.v[ev["store"]["local"]]
    shared=ev["kind"]=="Shared"
    if (not shared and (ev["kind"]!="Mut { kind: Default }" or ev["loan"] is None)
            or not v["ref"] or shared!=v["immutable_ref"] or shared!=v["copy_type"]
            or v["ty"]!=erased(b.events[j]["type"]) or b.site(j)["span"]!=b.site(i)["span"]):
        return
    return i


def edge_matches(b, i, j):
    issue, end = b.events[i],b.events[j]
    if (end["k"] != "LoanEnd" or end["place"] != issue["place"]
            or loan_key(issue) != loan_key(end) or end.get("imaginary")
            or tuple(end["successor"]) not in edges(b,end["at"])):
        return False
    # Unindexed endpoints were reconstructed on this exact region,
    # with entry fixed at the original assignment. Indexed ends must
    # appear on an exported kill or region-exit point.
    if end["loan"] is None:
        return end["issue"] == issue["at"] and end["region"] == issue["region"]
    return [end["successor"], end["loan"]] in b.raw["region_exits"]


def macro_call(b, n):
    s = b.site(n)
    if not s["macros"]:
        return
    exp, name = s["macros"][-1]
    return exp, name, tuple(s["callsite"])


def formatting_macro(b, i):
    issue = b.events[i]
    mac = macro_call(b,i)
    if not mac or issue["kind"]!="Shared" or issue["k"]!="Borrow":
        return
    if mac[1] not in FORMATTERS:
        return
    if any("FormatLiteral" in k for k in b.site(i)["lowering"]):
        return mac


FORMATTERS = {"println":"std::io::_print","print":"std::io::_print","format":"std::fmt::format",
              "eprintln":"std::io::_eprint","eprint":"std::io::_eprint"}


def formatting(b, i, j, ends):
    issue = b.events[i]
    mac = formatting_macro(b,i)
    if not mac:
        return
    label = mac[1]+"!"
    l = issue["place"]["local"]
    for t in b.participants[l]:
        if t.m.role not in ("dot","call") or not on_site(b,i,t.m):
            continue
        name = access_name(b,i,t.m)
        if not name:
            continue
        subject = quote(name)
        text = quote(label)+" borrows "+subject+" immutably"
        receipt = t.match(text+r" for formatting\.",text+r"\.",context=qualifier(b,i))
        if not receipt:
            continue
        b.record([i,j],[receipt],"formatting borrow of exact place")
        for n in ends:
            e = b.events[n]
            block = b.blocks[e["at"][0]]
            if (not edge_matches(b,i,n) or not on_site(b,n,t.m)
                    or e["at"] != block["end"] or block.get("callee") != FORMATTERS[mac[1]]
                    or macro_call(b,n) != mac):
                continue
            base = "[Tt]he immutable borrow of "+subject
            last = t.match(base+" ends when the call in "+quote(label)+r" returns\.",
                           base+" ends on return in "+quote(label)+r"\.", context=qualifier(b,n))
            if last:
                b.record([n],[receipt,last],"formatting borrow to macro call return")
        return


def borrows(b):
    by_loan = {}
    for j in b.kind["LoanEnd"]:
        if not b.rows[j]["rule"]:
            by_loan.setdefault(loan_key(b.events[j]),[]).append(j)
    for i in (b.kind["Borrow"] + b.kind["Reservation"]):
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        j = issue_store(b,i)
        if j is None:
            continue
        ends = by_loan.get(loan_key(b.events[i]),())
        formatting(b,i,j,ends)
        if not b.reasons[i]:
            receiver(b,i,j,ends)
        if not b.reasons[i]:
            slice_receiver(b,i,j,ends)


def mut_required(b, m, place):
    if place["projection"][:1] == ["deref"] and b.v[place["local"]]["ref"]:
        return False
    key = (m.binding.start,m.binding.stop)
    return any((x,y)==key and flag for x,y,_,_,flag in b.d.hir["editable"])


def method_end(b, i, n, t, label, verb, kind, ordinary, reborrow):
    if not on_site(b,n,t.m):
        return
    if reborrow:
        root = label.lstrip("*")
        base = "[Tt]he "+kind+" reborrow through "+quote(root)
    else:
        base = "[Tt]he "+kind+" borrow of "+quote(label)
    verb = quote(verb)
    return t.match(base+" ends when "+verb+r" returns\.",
                   base+" ends on return from "+verb+r"\.", context=qualifier(b,n))


def update(b,c):
    """The LHS of an operator assignment is an implicit receiver."""
    if (c.block.get("call_source")!="OverloadedOperator" or not c.block.get("method")
            or len(c.block["arguments"])!=2):
        return False
    app=only(row for row in b.d.hir["operation"] if row[4]==b.owner and
             row[-1]=="update" and list(row[:2])==c.site["span"])
    if not app or any(arg["span"]!=list(app[p:p+2]) for arg,p in zip(c.block["arguments"],(6,10))):
        return False
    op=b.d.source[app[7]:app[10]].strip().decode()
    method={"+=":"add", "-=":"sub", "*=":"mul", "/=":"div", "%=":"rem", "&=":"bitand",
            "|=":"bitor", "^=":"bitxor", "<<=":"shl", ">>=":"shr"}.get(op)
    return bool(method and c.function==method+"_assign")


def receiver(b, i, j, ends):
    """A single student-facing receiver action can have two MIR cuts.

    Check the reservation and activation separately. Require the exact
    receiver, the actual method on that receiver, both style predicates
    and the successful return edge for an 'until return' clause.
    """
    from rv3_calls import call
    issue = b.events[i]
    l = issue["place"]["local"]
    store = issue["store"]
    if store["projection"] or not b.scratch(store["local"]) or not b.root(l):
        return
    arg = only(k for k in b.users[store["local"]] if b.events[k]["k"] in {"Move","Copy"})
    if arg is None or b.definition(arg) != j or b.events[arg].get("ordinal") != 1:
        return
    invoke = call(b,arg)
    if not invoke or invoke.args.get(1)!=arg:
        return
    adjusted=not invoke.written and update(b,invoke)
    if not invoke.written and not adjusted:
        return
    result = b.events[invoke.result]
    block = invoke.block
    if not block.get("method") or block["arguments"][0]["callsite"] != b.site(i)["callsite"]:
        return
    family = result.get("callable")
    if not family and not adjusted and invoke.written[-1] != "method":
        return
    if adjusted and (family or issue["k"]!="Reservation" or b.site(i)["span"]!=block["arguments"][0]["span"]):
        return
    shared = issue["kind"]=="Shared"
    kind = "immutable" if shared else "mutable"
    activation = None
    if issue["k"]=="Reservation":
        if issue["loan"] is None or issue["kind"] != "Mut { kind: TwoPhaseBorrow }":
            return
        if b.raw["loans"][issue["loan"]].get("activate") != result["at"]:
            return
        activation = only(z for z in b.peers(result["at"],"Activation",issue["place"])
                          if b.events[z]["loan"]==issue["loan"])
        if activation is None:
            return
    elif not shared and issue["kind"] != "Mut { kind: Default }":
        return
    returning = only(n for n in ends if edge_matches(b,i,n) and b.events[n]["at"]==result["at"]
                     and b.events[n]["successor"]==result["successor"])
    reborrow = shared and issue["place"]["projection"] == ["deref"] and b.v[l]["ref"]
    for t in b.participants[l]:
        m = t.m
        if m.role not in ("call","dot") or not on_site(b,i,m) or not on_site(b,arg,m,anchor=False):
            continue
        source = access_name(b,i,m)
        if not source:
            continue
        label = quote(source)
        required = not shared and mut_required(b,m,issue["place"])
        reason = r" \(requires mut on "+quote(m.column)+r"\)" if required else ""
        for verb in invoke.names():
            method = quote(verb)
            context = qualifier(b,i)
            duration = False
            if family:
                if (family != ("Fn" if shared else "FnMut") or verb != b.root(l)
                        or issue["place"]["projection"]):
                    continue
                phrase = "an immutable" if shared else "a mutable"
                receipt = t.match("[Tt]he call takes "+phrase+" reference to the closure in "+label+reason+r"\.",
                                  label+r" borrowed for the call \("+kind+
                                  (", requires mut on "+label if required else "")+r"\)\.",context=context)
                if not receipt and b.v[l]["arg"]:
                    receipt = t.match("[Tt]he "+family+" call takes "+phrase+" reference to "+label+reason+r"\.",
                                      label+" borrowed for the "+family+r" call \("+kind+r"\)\.",context=context)
            else:
                action = "reborrows" if reborrow else "borrows"
                noun = "reborrow" if reborrow else "borrow"
                full = method+" "+action+" "+label+(" immutably" if shared else " mutably")+reason
                short = ("[Ii]mmutable" if shared else "[Mm]utable")+" "+noun+" of "+label+" for "+method+reason
                receipt = None
                if returning is not None:
                    receipt = t.match(full+r" until the call returns\.", short+r" until return\.",context=context)
                    duration = bool(receipt)
                if not receipt:
                    receipt = t.match(full+r"\.", short+r"\.",context=context)
            if not receipt:
                continue
            if (activation is not None and issue["place"]["projection"] == ["deref"]
                    and m.handle not in b.d.chosen and len(b.d.declared.get(m.handle, ())) > 1):
                from rv3_receipt_order import paired_receiver
                pair = paired_receiver(b, i, t, receipt, returning)
                if not pair or not duration:
                    continue
                refs, dedicated = pair
                if not dedicated:
                    b.record([i,j],refs,"mutable receiver reserved for this method")
                    b.record([activation,arg],refs,"receiver borrow activated as first method input")
                b.record([returning],refs,"NLL end at normal method return")
                return
            if activation is not None:
                b.record([i,j],[receipt],"mutable receiver reserved for this method")
                b.record([activation,arg],[receipt],"receiver borrow activated as first method input")
            else:
                b.record([i,j,arg],[receipt],"reference passed as receiver")
            if returning is not None:
                end = receipt if duration else method_end(
                    b,i,returning,t,source,invoke.function if not family else verb,kind,not family,reborrow)
                if end:
                    b.record([returning],[end],"NLL end at normal method return")
            return


def slice_receiver(b,i,j,ends):
    """An unsizing coercion can activate a reservation before the call."""
    from rv3_calls import call
    from rv3_contact import anchors, lane
    op = b.events[i]
    if (op["k"]!="Reservation" or op["kind"]!="Mut { kind: TwoPhaseBorrow }"
            or op["loan"] is None or op["place"]["projection"]):
        return
    at = b.raw["loans"][op["loan"]].get("activate")
    if not at:
        return
    activation = only(a for a in b.peers(at,"Activation",op["place"]) if b.events[a]["loan"]==op["loan"])
    read = only(b.peers(at,"Move",op["store"]))
    cast = only(b.peers(at,"Assignment"))
    if (activation is None or read is None or cast is None or b.definition(read)!=j
            or b.events[read]["op"]!="Cast" or b.events[read]["ordinal"]!=0
            or not b.events[cast].get("unsize_slice") or b.events[cast]["op"]!="Cast"):
        return
    arg = only(a for a in b.users[b.events[cast]["place"]["local"]] if b.events[a]["k"] in LEND|{"Move","Copy"})
    if arg is None or b.definition(arg)!=cast:
        return
    c = call(b,arg)
    if (not c or c.args.get(1)!=arg or not c.written or c.written[-1]!="method"
            or c.target()!=c.function or not c.argument(0)
            or list(c.argument(0)[:2])!=b.site(i)["span"]
            or c.block["arguments"][0]["callsite"]!=b.site(i)["callsite"]
            or c.block.get("bare_receiver",b.site(i)["span"])!=b.site(i)["span"]):
        return
    l = op["place"]["local"]
    fn = quote(c.function)
    for t, label in anchors(b,l,("dot","call")):
        if not on_site(b,i,t.m) or not on_site(b,read,t.m):
            continue
        name = quote(label)
        why = r" \(requires mut on "+name+r"\)" if mut_required(b,t.m,op["place"]) else ""
        start = fn+" borrows "+name+" mutably, as a slice"+why+r"\."
        reserve = t.match(start,start,context=qualifier(b,i))
        active = t.match("[Tt]he mutable borrow of "+name+" takes effect as Rust forms a slice reference for "+fn+r"\.",
                         "[Mm]utable borrow of "+name+" for the slice passed to "+fn+r"\.",context=qualifier(b,activation))
        if not reserve or not active:
            continue
        b.record([i,j],[reserve],"mutable receiver reserved before unsizing")
        b.record([activation,read,cast,arg],[active],"activation at cast to mutable slice")
        for n in ends:
            if not edge_matches(b,i,n) or b.events[n]["at"]!=c.block["end"]:
                continue
            for u, other in anchors(b,l):
                if other!=label or u.m.line!=c.written[3] or not lane(b,n,u.m):
                    continue
                base = "[Tt]he mutable borrow of "+name
                receipt = u.match(base+" ends when "+fn+r" returns\.",base+" ends on return from "+fn+r"\.",
                                  context=qualifier(b,n))
                if receipt:
                    b.record([n],[receipt],"slice borrow to method return",
                         rows={c.written[3]:"call completion"})
                    break
        return
