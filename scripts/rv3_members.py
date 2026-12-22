"""Read individual transfers into named products, preserving slot identity.

The MIR instruction which builds a tuple, ADT or array is shared by
all its inputs. Never substitute the type/shape of the product for a
receipt. Check the expression that makes a part, its own use, and the
actual field/index in both captions.
"""
from dataclasses import dataclass
import re

from rv3_arguments import sole
from rv3_borrows import issue_store
from rv3_calls import call
from rv3_results import result_names
from rv3_contact import access_name, column, lane, on_site, qualifier, field_at
from rv3_observe import only, quote, LEND, READS
from rv3_paths import check_path, written_row
from rv3_products import element
from rv3_receipts import binding_end, inputs, receipt as shape
from rv3_transfers import consequence, noncopy, operand, using


def assignment(b, i, m, end):
    from rv3_writes import written
    edit = written(b,i)
    goal = access_name(b,i,m,end)
    if not goal or not edit:
        return
    binding = b.binding(m,m.handle if end is None else m.endpoints[end])
    left,right = edit[6:8]
    if any(left<=a<z<=right and owner==b.owner and (x,y)==(binding.start,binding.stop)
           for a,z,_,_,owner,x,y,*_ in b.d.hir["use"]):
        return goal


def position(b, root, path, m, end=None):
    """Derive the exact component of the product for this operand.

    A field dot or an arrow may appear on the containing column if
    there is no finer one, e.g. the array where element 0 is filled.
    Another field of the same binding cannot serve as that column.
    """
    if not path:
        return assignment(b,root,m,end)
    l = b.events[root]["place"]["local"]
    shown = column(b,l,m,end,field=True)
    if not shown:
        return
    base = shown.partition(".")[0]
    key = b.binding(m,m.handle if end is None else m.endpoints[end])
    prefix = ()
    valid = {base}
    for writer,idx in path:
        dest = b.events[writer]
        agg = dest["aggregate"]
        k = agg["kind"]
        if k in ("struct","enum") and (len(agg["fields"])!=agg["arity"] or
                dest["type"].split("<")[0].split("::")[-1]!=agg["adt"]):
            return
        if k in ("struct","tuple"):
            field = agg["fields"][idx] if k=="struct" else str(idx)
            if prefix is not None:
                prefix += (idx,)
                if prefix in b.d.members[key] and field_at(b.d.members[key],prefix)!=field:
                    return
            base += "."+field
            valid.add(base)
        elif k=="array" and dest["type"].endswith("; %d]"%agg["arity"]):
            base += "[%d]"%idx
            prefix = None
        elif k=="enum" and (writer,idx)==path[-1]:
            if agg["arity"]!=1:
                base = element(agg,idx,base)
            elif agg["name"]=="Some" and dest["type"]=="std::option::Option<std::string::String>":
                base = "the String in "+base
            else:
                base = "the "+agg["name"]+" payload of "+base
        else:
            return
    if shown in valid:
        return base


@dataclass
class Source:
    start: int
    read: int
    what: str
    given: str
    indirect: tuple = ()
    activation: int | None = None


def source(b, root, sent, origin, *, edit=None):
    event = b.events[sent]
    e = b.events[origin]
    lo,hi = edit[:2] if edit else b.site(root)["span"]
    a,z = b.site(origin)["span"]
    if not lo <= a < z <= hi or b.site(origin)["macros"]:
        return
    if e["op"]=="Use":
        read = using(b,origin)
        if read is None:
            return
        q = b.events[read]
        if (re.sub(r"'\?\d+", "'_", q["type"])!=re.sub(r"'\?\d+", "'_", e["type"]) or
                b.site(read)["span"]!=[a,z]):
            return
        if q["k"]=="Copy" and q["copy_type"] and event["copy_type"]:
            return Source(origin,read,"copy","a copy of ")
        if noncopy(q) and noncopy(event):
            return Source(origin,read,"move","the value moved from ")
        return
    if e["op"]!="Ref":
        return
    read = only(b.peers(e["at"],LEND))
    if read is None or issue_store(b,read)!=origin:
        return
    q = b.events[read]
    if b.site(read)["span"]!=[a,z]:
        return
    slot = b.v[e["place"]["local"]]
    if not slot["ref"]:
        return
    if q["kind"]=="Shared" and event["copy_type"] and slot["immutable_ref"]:
        kind,what = "immutable","an immutable reference to "
    elif q["kind"].startswith("Mut ") and noncopy(event) and not slot["immutable_ref"]:
        kind,what = "mutable","a mutable reference to "
    else:
        return
    if q["k"]=="Reservation":
        if (q["loan"] is None or q["kind"]!="Mut { kind: TwoPhaseBorrow }" or
                b.raw["loans"][q["loan"]]["activate"]!=event["at"]):
            return
        enabled = only(i for i in b.peers(event["at"],"Activation")
                       if b.events[i]["loan"]==q["loan"] and b.events[i]["place"]==q["place"])
        if enabled is not None:
            return Source(origin,read,kind,what,activation=enabled)
        return
    tmp = q["place"]["local"]
    if not b.scratch(tmp):
        return Source(origin,read,kind,what)
    # A reference expression can be adjusted again for the field.
    # Follow only a unique dereference and assignment on that very
    # expression. The receipt does not state the implicit reborrow.
    if q["place"]["projection"]!=["deref"]:
        return
    first = only(b.defs[tmp])
    if first is None or b.site(first)["span"]!=[a,z] or sole(b,first,LEND)!=read:
        return
    issue = only(b.peers(b.events[first]["at"],"Borrow"))
    if (issue is None or issue_store(b,issue)!=first or b.events[issue]["kind"]!=q["kind"]
            or b.events[first]["place"]!={"local":tmp,"projection":[]}
            or not any(j[:2]==(a,z) and j[4]==b.owner for j in b.d.hir["address"])):
        return
    return Source(first,issue,kind,what,(read,origin))


def conditioned(b, n):
    def check(m, words, j, size):
        # A second clause can continue an arm named in the first.
        if not qualifier(b,n)(m,words,j,size):
            return False
        preceding = next((x for x,_ in reversed(words[:j+1]) if x), "")
        return check_path(b,n,m,preceding)
    return check


def identify(b, received, src, target, site):
    m = received.m
    n = site.read
    a,z = b.site(n)["span"]
    # The written operand must identify this binding in this body.
    # This also disambiguates nested shadowing where the HIR address
    # has the same spelling and row.
    endpoint = 0 if m.role=="arrow" else None
    key = b.binding(m,m.endpoints[0] if endpoint is not None else m.handle)
    if (not key or not any(a<=v[0]<v[1]<=z and v[4]==b.owner and
                          v[5:7]==(key.start,key.stop) for v in b.d.hir["use"])):
        return
    context = conditioned(b,n)
    full = site.given+src
    give = received.match("[Tt]his provides "+quote(full+" for "+target+"."),
                          quote(full+" supplies "+target+"."),context=context)
    if not give and site.what == "move":
        from rv3_link_offers import provided
        give = provided(b, received, site.start, site.read, src, target)
    if give:
        return give
    if site.what=="move" or site.what=="copy":
        verb = "[Mm]ove" if site.what=="move" else "[Cc]opy"
        tail = quote(src+" to "+target+".")
        extra = ""
        ty = b.events[n]["type"]
        if ty.startswith("&"):
            extra = "the "+("mutable" if site.what=="move" else "immutable")+" reference in "
        return received.match(verb+" from "+extra+tail,verb+" from "+tail,context=context)
    if site.activation is not None:
        return (received.match("[Tt]he new value needs a mutable reference to "+quote(src+"."),
                               "[Tt]he new value needs a mutable borrow of "+quote(src+"."),
                               context=context)
                or received.match(quote(f"Rust borrows {src} mutably as the reference enters the new value."),
                                  "[Mm]utable borrow of "+quote(src+" during construction."),context=context))
    hit = received.match(quote(target+" receives "+full+"."),
                         quote(src+" borrowed for "+target+" ("+site.what+")."),context=context)
    if hit:
        return hit
    # An arrow attached to a different endpoint cannot serve as the
    # second witness even if the wording on the source dot is right.
    if site.what=="immutable":
        return received.match("[Tt]he immutable borrow of "+quote(src+" starts here."),
                              quote(src+" borrowed (immutable)."),context=context)
    if (b.events[n]["place"]["projection"] or not any(
            (a,z)==(key.start,key.stop) and flag for a,z,_,_,flag in b.d.hir["editable"])):
        return
    return received.match("[Tt]he mutable borrow of "+quote(src+" starts here (requires mut on "+src+")."),
                          quote(src+" borrowed (mutable, requires mut on "+src+")."),context=context)


def receipt(b, t, i, site, src, target):
    noun = site.given+src
    name = target[0].upper()+target[1:] if target.startswith("the ") else target
    ctx = conditioned(b,site.read)
    end = binding_end(b,i,t.m.binding)
    if end and end>t.m.line:
        last = only(j for j,l in b.d.physical.items() if l==end)
        if last is None:
            return
        head = name+" receives "+noun
        hit = t.match(quote(head+" once the let ends on L%d."%last),
                      quote(name+" gets "+noun+" at binding (L%d)."%last),context=ctx)
        if hit:
            return hit
        label = column(b,b.events[i]["place"]["local"],t.m)
        if label and shape(b,i,t,label,inputs(b,i)):
            hit = t.match("[Tt]his prepares "+quote(noun+" for "+target+"."),
                          quote(noun+" prepared for "+target+"."),context=ctx)
            if not hit:
                hit = t.match("[Tt]his prepares "+quote(noun+" for "+target+" before binding."),
                              quote(name+" gets "+noun+" at binding."),context=ctx)
            if hit:
                return hit
        return
    return t.match(quote(name+" receives "+noun+"."),
                   "[Ss]tore "+quote(noun+" in "+target+"."),context=ctx)


def activated(b, site, src):
    e = b.events[site.read]
    for t in b.participants[e["place"]["local"]]:
        if t.m.role!="dot" or not on_site(b, site.activation,t.m):
            continue
        if operand(b,site.read,t.m,None)!=src:
            continue
        hit = t.match("[Tt]he mutable borrow of "+quote(src+" takes effect as the reference enters the new value."),
                      "[Mm]utable borrow of "+quote(src+" during construction."),context=conditioned(b,site.activation))
        if not hit:
            hit=t.match(quote(f"Rust borrows {src} mutably as the reference enters the new value."),
                        "[Mm]utable borrow of "+quote(src+" during construction."),context=conditioned(b,site.activation))
        if hit:
            return hit


def loss(b,site,src,goal):
    n = site.read
    line = written_row(b,n)
    hit = consequence(b,n,src,goal,line)
    if hit:
        return hit
    e = b.events[n]
    if e["type"]!="std::string::String" or e["place"]["projection"]:
        return
    for t in b.participants[e["place"]["local"]]:
        if t.m.role!="dot" or not on_site(b,n,t.m) or column(b,e["place"]["local"],t.m)!=src:
            continue
        hit = t.match([quote(src+" moves to "+goal+"."), quote("You can’t use "+src+"."),
                       quote("This String value isn’t Copy.")],
                      [quote(src+" moved to "+goal+"."),quote("Unusable."),quote(src+" isn’t Copy.")],
                      context=conditioned(b,n))
        if hit:
            return hit


def delivery(b,root,path,site):
    dest = b.events[root]["place"]["local"]
    l = b.events[site.read]["place"]["local"]
    if not b.root(l):
        return
    for t in b.participants[dest]:
        m = t.m
        if m.role!="dot" or m.end!=m.line or not on_site(b,site.read,m) or not lane(b,root,m):
            continue
        goal = position(b,root,path,m)
        if not goal:
            continue
        for s in (*b.overlays[0,l], *b.participants[l]):
            if s.m.role=="arrow":
                if position(b,root,path,s.m,1)!=goal:
                    continue
                endpoint = 0
            elif s.m.role=="dot":
                endpoint = None
            else:
                continue
            if s.m.end!=s.m.line or not on_site(b,site.read,s.m):
                continue
            src = operand(b,site.read,s.m,endpoint)
            if not src:
                continue
            cite = receipt(b,t,root,site,src,goal)
            if (not cite and endpoint==0 and site.what=="immutable" and src.startswith("*")
                    and not site.indirect and b.v[l]["ref"] and s.m.endpoints[1]==m.handle
                    and b.events[site.read]["place"]["projection"]==["deref"]):
                term = " an immutable reborrow through "+src[1:]+"."
                cite = t.match(quote(goal+" now holds"+term),quote(goal+" gets"+term),
                               context=conditioned(b,site.read))
            if not cite:
                continue
            start = identify(b,s,src,goal,site)
            if not start:
                continue
            hits = [start, cite]
            if site.what=="move":
                gone = loss(b,site,src,goal)
                if not gone:
                    continue
                hits.append(gone)
            if site.activation is not None:
                enabled = activated(b,site,src)
                if not enabled:
                    continue
                if enabled!=start:
                    hits.append(enabled)
            if site.indirect and site.what=="immutable":
                indirect = s.match("[Rr]ust reborrows "+quote(src+" through the temporary immutable reference."),
                                   "[Tt]he temporary reborrows "+quote(src+" immutably."),
                                   context=conditioned(b,site.indirect[0]))
                if indirect:
                    return hits+[indirect],site.indirect
            return hits,()


def produced(b, root, path, n, start):
    """A successful call result going to a particular slot.

    A literal array and a struct literal may call the same method
    twice on one row. Identify the invocation by the unique writer of
    the value in this exact input position, never by the callee alone.
    """
    result = b.events[start]
    sent = b.events[n]
    c = call(b,start)
    if not c or c.result!=start:
        return
    x,y = b.site(root)["span"]
    a,z = b.site(start)["callsite"]
    if not x <= a < z <= y:
        return
    ty = result["type"]
    l = b.events[root]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if m.role!="dot" or m.end!=m.line or not on_site(b,start,m) or not lane(b,root,m):
            continue
        place = position(b, root, path, m)
        if not place:
            continue
        title = "T"+place[1:] if place.startswith("the ") else place
        for fn in result_names(b,c):
            ctx = conditioned(b, start)
            hit = None
            if noncopy(sent):
                noun = "a String" if ty=="std::string::String" else "a value"
                take = "owns" if ty=="std::string::String" else "holds"
                hit = t.match(quote(title+" now "+take+" "+noun+" moved from "+fn+"’s result."),
                              quote(title+" gets "+noun+" from "+fn+" (moved)."),context=ctx)
                kind = {"std::boxed::Box":"Box","std::vec::Vec":"Vec","std::string::String":"String"}.get(ty.split("<")[0])
                if kind and not hit:
                    hit = t.match("[Tt]he "+quote(kind+" from "+fn+" goes into "+place+"."),
                                  quote(fn+" supplies the "+kind+" for "+place+"."),context=ctx)
            elif sent["copy_type"]:
                hit = t.match(quote(title+" now holds a value received from "+fn+"’s result."),
                              quote(title+" gets a value from "+fn+" (received)."),context=ctx)
            if not hit:
                hit = t.match(quote(title+" receives the result of "+fn+"."),
                              quote("Store the result of "+fn+" in "+place+"."),context=ctx)
            if hit:
                return hit


def stored_product(b, root, path, j):
    """A nested item must have its own receipt as well as its children."""
    made = b.events[j]
    product = made["aggregate"]
    if product["kind"]=="struct":
        title = product["adt"]
    elif product["kind"]=="tuple":
        title = "tuple"
    elif product["kind"]=="enum":
        title = product["adt"]
    else:
        title = None
    dest = b.events[root]["place"]["local"]
    for t in b.participants[dest]:
        if t.m.role!="dot" or not on_site(b,j,t.m) or not on_site(b,root,t.m):
            continue
        name = position(b,root,path,t.m)
        if not name:
            continue
        ctx = conditioned(b,j)
        if title:
            kind = ("an " if title[0] in "AEIOU" else "a ")+title+"."
            hit = t.match(quote(name+" now holds "+kind),quote(name+" holds "+kind),context=ctx)
            if hit:
                return hit


def constant_some(b, root, path, j):
    """A Copy aggregate can be fresh. Its value and its literal payload
    are two adjacent statements on one member, never a copy by type."""
    made = b.events[j]
    product = made["aggregate"]
    if (made["k"] != "Assignment" or made["op"] != "Aggregate"
            or made["type"].partition("<")[0] != "std::option::Option"
            or product.get("adt") != "Option" or product.get("kind") != "enum"
            or product.get("name") != "Some" or product.get("variant") != 1
            or product.get("fields") != ["0"] or product.get("arity") != 1
            or product.get("constants") != [0] or inputs(b, j) != {}):
        return
    dest = b.events[root]["place"]["local"]
    for t in b.participants[dest]:
        if t.m.role != "dot" or not on_site(b, j, t.m) or not on_site(b, root, t.m):
            continue
        name = position(b, root, path, t.m)
        if not name:
            continue
        store = quote(name + " now holds a value of type Option.")
        hit = t.match([store, quote("Its Some payload is the constant written here.")],
                      [store, quote("Its Some payload is a constant.")],
                      context=conditioned(b, j))
        if hit:
            return hit


def constant(b,root,path):
    writer = path[-1][0]
    dest = b.events[root]["place"]["local"]
    for t in b.participants[dest]:
        if t.m.role!="dot" or not on_site(b,writer,t.m):
            continue
        addr = position(b,root,path,t.m)
        if addr:
            hit = t.match(quote(addr+" receives a constant."),quote("Store a constant in "+addr+"."),
                          context=conditioned(b,writer))
            if hit:
                return hit


def supply(b,root,path,n):
    i,_ = path[-1]
    ancestors = tuple(step[0] for step in path)
    origin = b.definition(n)
    if origin is None or origin in ancestors or sole(b,origin,READS)!=n:
        return
    e = b.events[origin]
    sent = b.events[n]
    a,z = b.site(i)["span"]
    lo,hi = b.site(origin)["callsite"]
    if (e["type"]!=sent["type"] or not (noncopy(sent) or sent["copy_type"])
            or not a<=lo<hi<=z):
        return
    if e["k"]=="CallResult":
        hit = produced(b,root,path,n,origin)
        if not hit:
            return
        ids = [origin,n]
        if not all(b.reasons[j] or b.rows[j]["rule"] for j in ids):
            b.record(ids,[hit],"call result in identified product component",via=ancestors)
        return ids,[hit]
    if e["op"]=="Aggregate":
        if b.site(origin)["macros"]:
            return
        slots = inputs(b,origin)
        if slots is None:
            return
        if not slots and (hit := constant_some(b, root, path, origin)):
            b.record([origin, n], [hit], "Some with one constant operand in this field", via=ancestors)
            return [origin, n], [hit]
        agg = e["aggregate"]
        hits = []
        known = set()
        complete = bool(agg["arity"])
        for pos in range(agg["arity"]):
            child = path+((origin,pos),)
            if pos in slots:
                proved = supply(b,root,child,slots[pos])
                if not proved:
                    complete = False
                    continue
                used,refs = proved
                if known.intersection(used):
                    complete = False
                known.update(used)
            elif c:=constant(b,root,child):
                refs = [c]
            else:
                complete = False
                continue
            if any(h in hits for h in refs):
                complete = False
            hits.extend(refs)
        received = stored_product(b,root,path,origin)
        if complete and received:
            ids = [origin,n]
            hits.append(received)
            b.record(ids,hits,"nested product at fully stated destination",via=(*ancestors,*sorted(known)))
            return ids+sorted(known),hits
        return
    site = source(b,i,n,origin)
    if not site:
        return
    found = delivery(b,root,path,site)
    if not found:
        return
    hits,reborrow = found
    ids = [j for j in (site.read,site.start,site.activation,n,*reborrow) if j is not None]
    if not all(b.reasons[j] or b.rows[j]["rule"] for j in ids):
        b.record(ids,hits,"named product slot with identified "+site.what+" input",
                 via=(*ancestors,*(j for j in site.indirect if j not in ids)))
    return ids,hits


def staged_writes(b):
    """Follow the previous definition across the success of any
    replacement drop. The handoff never credits that drop itself.
    """
    from rv3_writes import written
    for i in b.kind["Assignment"]:
        event = b.events[i]
        l = event["place"]["local"]
        if event["op"]!="Use" or not b.root(l) or b.site(i)["macros"]:
            continue
        n = using(b,i)
        if n is None:
            continue
        j = b.definition(n)
        if j is None or sole(b,j,READS)!=n:
            continue
        use = b.events[n]
        init = b.events[j]
        if (use["type"]!=init["type"] or not (noncopy(use) or use["copy_type"])
                or re.sub(r"'\?\d+", "'_", event["type"])!=re.sub(r"'\?\d+", "'_", init["type"])):
            continue
        edit = written(b,i)
        if (not edit or edit[-1]!="assign" or b.site(j)["span"]!=list(edit[10:12])
                or any(k!=i and b.events[k]["place"]==event["place"] and
                       written(b,k)==edit for k in b.defs[l])):
            continue
        site = source(b,i,n,j,edit=edit)
        if not site:
            continue
        result = delivery(b,i,(),site)
        if not result:
            continue
        hits,extra = result
        ids = [site.read,site.start,n,i,*extra]
        if site.activation is not None:
            ids.append(site.activation)
        if not all(b.reasons[j] or b.rows[j]["rule"] for j in ids):
            b.record(ids,hits,"staged assignment with identified "+site.what+" input",
                     via=tuple(x for x in site.indirect if x not in ids))


def members(b):
    staged_writes(b)
    for i in b.kind["Assignment"]:
        p = b.events[i]
        if not p.get("aggregate") or p["aggregate"]["kind"] not in ("array","tuple","struct","enum"):
            continue
        if p["place"]["projection"] or not b.root(p["place"]["local"]) or b.site(i)["macros"]:
            continue
        for idx,n in (inputs(b,i) or {}).items():
            if not b.reasons[n]:
                supply(b,i,((i,idx),),n)
