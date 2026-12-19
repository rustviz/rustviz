"""Read transfers to a function's return place."""
import re
from rv3_borrows import issue_store
from rv3_arguments import operator, operator_glyph
from rv3_calls import call, logo
from rv3_contact import access_name, column, lane, on_site, qualifier
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_receipts import inputs
from rv3_results import result_names
from rv3_sums import sum_slot
from rv3_transfers import using, operand, arrow_phrase, noncopy, consequence


def unlabelled(b,i):
    c = call(b,i)
    if not c:
        return
    keys = set(result_names(b,c)) | {operator(b,c)}
    if "format!" in keys:
        keys.add("return")
    line = written_row(b,i)
    for t in b.lines[line]:
        if (t.m.role=="arrow" and t.m.endpoints==(None,None) and lane(b,i,t.m)
                and t.m.symbols[1]=="caller" and t.m.symbols[0] in keys):
            yield t


def caller(b,i):
    c = call(b,i)
    if not c or b.events[i]["place"]["projection"]:
        return
    for t in unlabelled(b,i):
        if operator(b,c)=="+":
            if t.m.symbols[0]!="+" or b.raw["kind"] not in ("Closure","Fn","AssocFn"):
                continue
            who="closure" if b.raw["kind"]=="Closure" else "function"
            phrase="[Tt]he "+who+r" returns the result of \+\."
            hit=t.match(phrase,phrase,context=qualifier(b,i))
            if hit:
                b.record([i],[hit],"addition result supplied to caller",unbound="arrow")
                return
            continue
        for fn in result_names(b,c):
            if fn=="format!" and b.v[0]["ty"]=="std::string::String":
                hit = t.match(r"[Tt]his function returns the String that format! builds\.",
                              r"[Tt]he formatted String is returned\.",context=qualifier(b,i))
            else:
                tail = quote(" call to "+fn+" supplies this function’s return value.")
                hit = t.match("[Tt]he"+tail,quote(fn+"’s result is returned."),context=qualifier(b,i))
            if hit:
                b.record([i],[hit],"call result supplied to caller",
                         unbound="arrow")
                return


def deliver(b,n,what):
    e = b.events[n]
    if not noncopy(e) and not (e["k"]=="Copy" and e["copy_type"]):
        return
    for t in b.overlays[0,e["place"]["local"]]:
        if t.m.role!="arrow" or t.m.endpoints[1] or t.m.symbols[1]!="caller" or not on_site(b,n,t.m):
            continue
        src = operand(b,n,t.m,0)
        if not src:
            continue
        hit = t.match(*arrow_phrase(b,n,src,what),context=qualifier(b,n))
        if not hit:
            continue
        if noncopy(e):
            lost = consequence(b,n,src,what,t.m.line)
            if lost:
                if (b.raw["kind"] == "Closure" and what == "the return value"
                        and not e["place"]["projection"]):
                    # An unsplit source cannot take the place of a
                    # closure's conditional return leg if its label
                    # has been removed from the marker.
                    from rv3_link_whole_returns import located
                    if not located(b, n, b.by_target[lost[0]].m):
                        continue
                return [hit,lost]
        else:
            return [hit]


def returned_slot(agg,idx,container):
    from rv3_products import element
    if agg["kind"] in ("tuple","array","struct") or agg["kind"]=="enum" and agg["arity"]>1:
        return element(agg,idx,container)
    if agg["kind"]=="enum" and agg["arity"]==1:
        return "the "+agg["name"]+" payload of "+container


def destinations(b,i,agg,idx,n,container):
    slot=returned_slot(agg,idx,container)
    if not slot:
        return
    if (agg["kind"]=="enum" and agg["adt"]=="Option"
            and agg["name"]=="Some" and b.events[n]["type"]=="std::string::String"
            and b.events[i]["type"]=="std::option::Option<std::string::String>"):
        # None contains no String. With a single plain String the
        # material in the return value identifies this unique field.
        yield "the String in "+container
    yield slot


def producers(b):
    """Follow only the exact inputs of each aggregate assigned to _0.
    Several products on the same line may belong to different arms."""
    work=list(b.defs[0])
    seen=set()
    while work:
        i=work.pop()
        if i in seen:
            continue
        seen.add(i)
        if b.events[i]["place"]["projection"]:
            continue
        if b.events[i]["k"]=="CallResult":
            if (c:=call(b,i)):
                yield c
        else:
            for n in (inputs(b,i) or {}).values():
                if (j:=b.definition(n)) is not None:
                    work.append(j)


def return_arrow(b,c,t):
    """Disambiguate identical constructor names by the visible arrow
    order and the order of their source tokens. Check every matching
    function glyph against its HIR token. A glyph may have a sentence
    about an input instead of a bare name. Only the arrow is cited."""
    symbol=t.m.symbols
    row=b.lines[t.m.line]
    if t.m.binding:
        return
    labels=[m for m in row if m.m.role=="fn" and m.m.symbols==symbol
            and m.m.endpoints==(None,None) and m.m.lane==t.m.lane]
    arrows=[m for m in row if m.m.role=="arrow" and m.m.symbols==symbol
            and m.m.endpoints==(None,None) and m.m.lane==t.m.lane]
    if operator_glyph(b,c,t):
        return c.function
    if not c.written or symbol[0] not in c.names():
        return
    same=[f for f in producers(b) if f.written and f.written[8]==t.m.line
          and symbol[0] in f.names() and lane(b,f.result,t.m)]
    if not len(arrows)==len(labels)==len(same) or not same:
        return
    for subset in (arrows,labels):
        if len({m.m.hit[1] for m in subset})!=len(subset):
            return
        subset.sort(key=lambda m:m.m.hit[1])
    if len({f.written[6] for f in same})!=len(same):
        return
    same.sort(key=lambda f:f.written[6])
    glyph=re.compile(r"(?<![\w:])"+quote(symbol[0])+r"(?![\w:])")
    for f,arrow,label in zip(same,arrows,labels,strict=True):
        if (not logo(f,label.m) or not all(glyph.search(w) for w in label.m.words)
                or (arrow.target==t.target)!=(f.result==c.result)):
            return
    return symbol[0]


def product(b,i,parts,container="the return value",parents=()):
    from rv3_link_return_refs import copied_container, literal, receipt
    e = b.events[i]
    agg = e["aggregate"]
    receipts = []
    delivered = []
    for idx,n in parts.items():
        goals=list(destinations(b,i,agg,idx,n,container))
        if not goals:
            return
        maker = b.definition(n)
        if maker is None:
            continue
        a,z = b.site(i)["callsite"]
        x,y = b.site(maker)["callsite"]
        if not a<=x<y<=z:
            continue
        out = b.events[maker]
        read=b.events[n]
        if out["type"]!=read["type"] or not (noncopy(read) or read["copy_type"]):
            continue
        src = using(b,maker)
        if src is not None and read["copy_type"]==b.events[src]["copy_type"]:
            got=only(hit for what in goals if (hit:=deliver(b,src,what)))
            if got:
                b.record([src,maker,n],got,"transfer to selected return slot")
                receipts.extend(got)
                delivered.extend([src,maker,n])
        elif out["k"]=="CallResult" and noncopy(read):
            c = call(b,maker)
            if not c:
                continue
            proofs=[]
            for t in unlabelled(b,maker):
                if operator(b,c)=="+":
                    if not parents and (hit:=sum_slot(b,c,t,i,n,idx)):
                        proofs.append(hit)
                    continue
                fn=return_arrow(b,c,t)
                if not fn or fn not in result_names(b,c):
                    continue
                for what in goals:
                    hit = t.match("[Tt]he value returned by "+quote(fn+" moves to "+what+"."),
                                  "[Mm]ove from "+quote(fn+"’s result to "+what+"."),
                                  context=qualifier(b,maker))
                    if not hit and parents:
                        head="["+what[0].upper()+what[0].lower()+"]"
                        hit=t.match("[Tt]he result of "+quote(fn+" goes into "+what+"."),
                                    head+quote(what[1:]+" gets "+fn+"’s result."),context=qualifier(b,maker))
                    if hit:
                        proofs.append(hit)
            if (got:=only(proofs)):
                b.record([maker,n],[got],"inner call fills selected return slot",unbound="arrow")
                receipts.append(got)
                delivered.extend([maker,n])
        elif out["op"]=="Ref" and len(goals)==1:
            proof=only(receipt(b,i,n,maker,parents,goals[0]))
            if proof:
                ids,via,found=proof
                b.record(ids,found,"reference supplied to a returned member",via=via,unbound="arrow")
                receipts.extend(found)
                delivered.extend(ids+via)
        elif (maker not in parents and len(goals)==1
                and (noncopy(read) or copied_container(b,i,n,maker,parents))
                and only(j for j in b.users[out["place"]["local"]]
                         if b.events[j]["k"]!="DropSite" or b.rows[j]["rule"]!="C7")==n
                and (inner:=inputs(b,maker))):
            completed=product(b,maker,inner,goals[0],parents+(i,))
            if completed:
                got,via,roles=completed
                b.record([n],got,"nested result fills enclosing return slot",
                         via=via+[maker],unbound=roles)
                receipts.extend(got)
                delivered.extend(via+[maker,n])
    if not all((q in delivered and b.reasons[q]) or b.rows[q]["rule"] for q in parts.values()):
        return
    if agg.get("constants"):
        if agg["kind"] not in ("struct","tuple","array"):
            return
        line = max((written_row(b,b.definition(n)) for n in parts.values()
                    if b.definition(n) is not None),default=written_row(b,i))
        for idx in agg["constants"]:
            dst=returned_slot(agg,idx,container)
            evidence = [t.match("[Aa] constant goes into "+quote(dst+"."),
                                quote(dst+" receives a constant."),context=qualifier(b,i))
                        for t in b.lines[line] if t.m.role=="arrow" and t.m.endpoints==(None,None)
                        and t.m.symbols==("return","caller") and lane(b,i,t.m)]
            if agg["kind"]=="tuple" and line==written_row(b,i) and dst.startswith("the "):
                if not any(evidence):
                    evidence.extend(literal(b,i,idx,dst))
                # A return sign has no function token or binding. A
                # link to an actual callee is a different destination.
                evidence.extend(t.match("[Tt]"+quote(dst[1:]+" receives a constant."),
                                "[Ss]tore a constant in "+quote(dst+"."),context=qualifier(b,i))
                        for t in b.lines[line] if t.m.role=="fn" and t.m.endpoints==(None,None)
                        and t.m.handle is None and not t.m.binding and not t.m.column
                        and t.m.symbols==("↩","") and lane(b,i,t.m))
            got = only(x for x in evidence if x)
            if not got:
                return
            receipts.append(got)
    if receipts:
        roles={h:("fn" if b.by_target[h].m.symbols==("↩","") else "arrow") for h,*_ in receipts}
        before=len(b.conclusions)
        b.record([i],receipts,"assembled caller result, all required slots",
                 via=delivered,unbound=roles)
        if len(b.conclusions)>before:
            return receipts,delivered,roles


def shared_return(b,i):
    e = b.events[i]
    j = only(b.peers(e["at"],"Borrow"))
    if (j is None or b.events[j]["kind"]!="Shared" or issue_store(b,j)!=i
            or not b.v[0]["immutable_ref"]):
        return
    place = b.events[j]["place"]
    l = place["local"]
    if place["projection"]!=["deref"] or not b.v[l]["immutable_ref"]:
        return
    if b.root(l):
        # A bare shared reference returned by name is Copy, even if
        # the internal rvalue is Ref(*r). Never apply this to &*r.
        if (not b.v[l]["copy_type"] or b.v[l]["ty"]!=b.v[0]["ty"]
                or b.events[j]["loan"] is not None):
            return
        for t in b.overlays[0,l]:
            if t.m.role!="arrow" or t.m.endpoints[1] or not on_site(b,i,t.m):
                continue
            name = column(b,l,t.m,0)
            src = b.binding(t.m,t.m.endpoints[0])
            if not name or not any(
                    u[4]==b.owner and u[5:7]==(src.start,src.stop) and list(u[:2])==b.site(i)["span"]
                    for u in b.d.hir["use"]):
                continue
            hit = t.match("[Cc]opy from "+quote(name+" to the return value."),
                          "[Cc]opy "+quote(name+" to the return value."),context=qualifier(b,i))
            if hit:
                b.record([i,j],[hit],"bare Copy reference returned without conversion")
                return
        return
    prev = only(b.defs[l])
    if prev is None or not b.scratch(l) or not b.reaches(prev,j) or b.site(prev)["span"]!=b.site(i)["span"]:
        return
    ref = only(k for k in b.peers(b.events[prev]["at"],"Borrow") if issue_store(b,k)==prev)
    if ref is None or b.events[ref]["kind"]!="Shared":
        return
    for t in b.overlays[0,b.events[ref]["place"]["local"]]:
        if t.m.role!="arrow" or t.m.endpoints[1] or not on_site(b,i,t.m):
            continue
        src = access_name(b,ref,t.m,0)
        if not src:
            continue
        hit = t.match("[Tt]his function takes an immutable reference to "+quote(src+" and returns an immutable reborrow."),
                      [quote(src+" is borrowed (immutable)."),r"The function returns an immutable reborrow\."],
                      context=qualifier(b,i))
        if hit:
            b.record([ref,prev,j,i],[hit],"reference to projected place reborrowed for caller")
            return


def returns(b):
    for i in b.defs[0]:
        e = b.events[i]
        if e["place"]["projection"] or b.rows[i]["rule"] or b.reasons[i]:
            if not e.get("aggregate"):
                continue
        if b.raw["kind"].startswith("Static"):
            continue
        elif e["k"]=="CallResult":
            caller(b,i)
        elif (n:=using(b,i)) is not None:
            receipts = deliver(b,n,"the return value")
            if receipts:
                b.record([n,i],receipts,"named place returned to caller")
        elif e["op"]=="Ref":
            shared_return(b,i)
        elif (parts:=inputs(b,i)) is not None:
            product(b,i,parts)
