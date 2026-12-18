"""Read transfers to a function's return place."""
from rv3_borrows import issue_store
from rv3_arguments import operator
from rv3_calls import call
from rv3_contact import access_name, column, lane, on_site, qualifier
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_receipts import inputs
from rv3_results import result_names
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
        for fn in result_names(b,c):
            if fn=="format!" and b.v[0]["ty"]=="std::string::String":
                hit = t.match(r"[Tt]his function returns the String that format! builds\.",
                              r"[Tt]he formatted String is returned\.",context=qualifier(b,i))
            else:
                tail = quote(" call to "+fn+" supplies this function’s return value.")
                alt = "(?:"+quote(fn)+"|"+quote(fn[:1].lower()+fn[1:])+")"
                hit = t.match("[Tt]he"+tail,alt+r"’s result is returned\.",context=qualifier(b,i))
            if hit:
                b.record([i],[hit],"call result supplied to caller",
                         unbound="arrow")
                return


def deliver(b,n,what):
    e = b.events[n]
    if not noncopy(e) and not (e["k"]=="Copy" and e["copy_type"]):
        return
    for t in b.overlays[0,e["place"]["local"]]:
        if t.m.role!="arrow" or t.m.endpoints[1] or not on_site(b,n,t.m):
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
                return [hit,lost]
        else:
            return [hit]


def product(b,i,parts):
    e = b.events[i]
    agg = e["aggregate"]
    receipts = []
    delivered = []
    for idx,n in parts.items():
        if agg["kind"]=="struct":
            what = "field "+agg["fields"][idx]+" of the return value"
        elif agg["kind"]=="enum" and agg["arity"]==1:
            what = "the "+agg["name"]+" payload of the return value"
        else:
            return
        maker = b.definition(n)
        if maker is None:
            continue
        a,z = b.site(i)["callsite"]
        x,y = b.site(maker)["callsite"]
        if not a<=x<y<=z:
            continue
        out = b.events[maker]
        src = using(b,maker)
        if src is not None and b.events[n]["copy_type"]==b.events[src]["copy_type"]:
            got = deliver(b,src,what)
            if got:
                b.record([src,maker,n],got,"transfer to selected return slot")
                receipts.extend(got)
                delivered.extend([src,maker,n])
        elif out["k"]=="CallResult" and noncopy(b.events[n]):
            c = call(b,maker)
            if not c:
                continue
            for t in unlabelled(b,maker):
                for fn in result_names(b,c):
                    got = t.match("[Tt]he value returned by "+quote(fn+" moves to "+what+"."),
                                  "[Mm]ove from "+quote(fn+"’s result to "+what+"."),
                                  context=qualifier(b,maker))
                    if got:
                        b.record([maker,n],[got],"inner call fills selected return slot",
                         unbound="arrow")
                        receipts.append(got)
                        delivered.extend([maker,n])
                        break
    if not all((q in delivered and b.reasons[q]) or b.rows[q]["rule"] for q in parts.values()):
        return
    if agg.get("constants"):
        if agg["kind"]!="struct":
            return
        line = max((written_row(b,b.definition(n)) for n in parts.values()
                    if b.definition(n) is not None),default=written_row(b,i))
        for idx in agg["constants"]:
            dst = "field "+agg["fields"][idx]+" of the return value"
            evidence = [t.match("[Aa] constant goes into "+quote(dst+"."),
                                quote(dst+" receives a constant."),context=qualifier(b,i))
                        for t in b.lines[line] if t.m.role=="arrow" and t.m.endpoints==(None,None)
                        and t.m.symbols==("return","caller") and lane(b,i,t.m)]
            got = only(x for x in evidence if x)
            if not got:
                return
            receipts.append(got)
    if receipts:
        b.record([i],receipts,"assembled caller result, all required slots",
                         via=delivered,unbound="arrow")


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
