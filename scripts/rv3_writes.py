"""Stores, including writes through a pointer, updates, and replaced fields."""
from rv3_observe import only, quote
from rv3_contact import access_name, qualifier, column, on_site
from rv3_borrows import mut_required
from rv3_transfers import using, noncopy
from rv3_calls import call


def written(b,i):
    a,z = b.site(i)["span"]
    return only(op for op in b.d.hir["operation"]
                if op[4]==b.owner and op[-1] in ("update","assign")
                and (a,z) in (op[:2],op[6:8]))


def field_in_test(b, i, edit):
    """A projected write in a let-chain test needs a dedicated lane proof.

    Its right-hand block precedes the then body. In a lowered while the
    synthetic else can contain the entire test. Neither that span nor a
    missing lane proves the field update.
    """
    p = b.events[i]["place"]
    if (edit and edit[-1] == "assign" and len(p["projection"]) > 1
            and p["projection"][0] == "deref" and b.v[p["local"]]["ref"]):
        from rv3_link_let_moves import chain
        return chain(b, i, edit, "When Rust matches Some, ")


def checked(b,i):
    """Recover the actual result moved out of a built-in checked operation.

    A hidden status bit or the fact a number was read isn't evidence
    that the first component made it to the destination.
    """
    j = using(b,i)
    if j is None:
        return
    use = b.events[j]
    l = use["place"]["local"]
    if (not b.scratch(l) or use["place"]["projection"]!=[dict(field=0)]
            or use["k"]!="Move" or not use["copy_type"] or use["type"]!=b.events[i]["type"]):
        return
    k = only(b.defs[l])
    if k is None:
        return
    out = b.events[k]
    bb = b.blocks[out["at"][0]]
    mode = bb.get("overflow")
    if (out["op"]!="Operator" or not mode or mode["normal"]!=use["at"]
            or bb["end"]!=[out["at"][0],out["at"][1]+1] or use["at"][1]!=0
            or b.pred[tuple(use["at"])]!={tuple(bb["end"])}
            or out["operator"]!=mode["op"]+"WithOverflow" or out["place"]["projection"]
            or b.site(k)["span"]!=b.site(i)["span"]
            or only(b.peers(bb["end"],"Move",dict(local=l,projection=[dict(field=1)]))) is None):
        return
    return j


def new_string(b,i,edit):
    """Follow the staged RHS and the exact drop/write pair."""
    write = b.events[i]
    place = write["place"]
    l = place["local"]
    use = using(b,i)
    if use is None or not noncopy(b.events[use]) or write["type"]!="std::string::String":
        return
    j = b.definition(use)
    if j is None or b.events[j]["k"]!="CallResult" or b.site(j)["span"]!=list(edit[10:12]):
        return
    c = call(b,j)
    if not c or c.target()!="String::from" or c.block["callee"]!="std::convert::From::from":
        return
    before = only(b.peers(b.events[j]["successor"],"DropSite",place))
    if before is None:
        return
    prev = b.events[before]
    if not prev["tracked"] or not prev["replace"] or prev["normal"]!=write["at"]:
        return
    for t in b.participants[l]:
        if t.m.role!="dot" or not on_site(b,i,t.m) or not mut_required(b,t.m,place):
            continue
        name = access_name(b,i,t.m)
        if not name or t.m.column!=name:
            continue
        root = name.partition(".")[0]
        if place in prev["absent"] and not prev["initialized"] and b.rows[before]["rule"]=="C7":
            moves = [k for k in b.users[l] if b.events[k]["place"]==place and noncopy(b.events[k])
                     and b.reaches(k,before) and b.pred[tuple(write["at"])]=={tuple(prev["at"])}]
            if not moves:
                continue
            reason = " (requires mut on "+root+")."
            description = (quote(name)+r" (?:owns a String from String::from again after the move|"
                           r"again owns a String from String::from)"+quote(reason))
            hit = t.match([description,
                           quote("This write runs no destructor for "+name+".")],
                          [quote(name+" gets a new String from String::from"+reason),
                           quote("No destructor for "+name+".")],context=qualifier(b,i))
        elif place in prev["initialized"] and place not in prev["absent"] and b.reasons[before]:
            verb = " now owns"
            if any(" reassignment, " in text for text in t.m.words):
                from rv3_overwrites import sequence
                if not all(sequence(b, t.m, text) for text in t.m.words):
                    continue
                verb = " owns"
            hit = t.match(quote(name+verb+" the replacement String moved from String::from’s result (requires mut on "+root+")."),
                          quote(name+" gets the replacement String from String::from (moved, requires mut on "+root+")."),
                          context=qualifier(b,i))
        else:
            continue
        if hit:
            b.record([j,use,i],[hit],"staged String explicitly received by updated place")
            return


def receive_result(b, i, edit):
    """The right side finished before the old contents could be dropped.

    Follow that result to the actual store. The replacement destructor
    has a different occurrence, possibly even a different guard. No
    claim about that destructor follows from this receipt.
    """
    from rv3_arguments import sole
    from rv3_results import result_names
    from rv3_contact import column
    write = b.events[i]
    use = using(b, i)
    if use is None or not noncopy(b.events[use]):
        return
    origin = b.definition(use)
    if (origin is None or b.events[origin]["k"] != "CallResult"
            or sole(b, origin) != use or b.site(origin)["callsite"] != list(edit[10:12])
            or b.site(i)["span"] != list(edit[6:8])):
        return
    source = b.events[origin]
    c = call(b, origin)
    if (not c or source["type"] != write["type"] or source["type"] != b.events[use]["type"]
            or source["place"] != b.events[use]["place"]):
        return
    l = write["place"]["local"]
    for t in b.overlays[1,l] + b.participants[l]:
        m = t.m
        if m.role not in ("dot", "arrow") or not on_site(b, i, m) or not on_site(b, origin, m):
            continue
        label = access_name(b, i, m, 1 if m.role == "arrow" else None)
        if not label or (m.role == "dot" and label.lstrip("*") != m.column
                         and (write["place"]["projection"] or label != column(b, l, m))):
            continue
        name = quote(label)
        for fn in result_names(b, c):
            maker = quote(fn)
            if m.role == "arrow":
                if m.symbols[0] != fn or b.binding(m,m.endpoints[0]):
                    continue
                hit = t.match("[Tt]he value returned by " + maker + " moves to " + name + r"\.",
                              "[Mm]ove from " + maker + "’s result to " + name + r"\.",
                              context=qualifier(b, i))
            else:
                hit = t.match(name + " receives the result of " + maker + r"\.",
                              "[Ss]tore the result of " + maker + " in " + name + r"\.",
                              context=qualifier(b, i))
                if not hit and write["type"] == "std::string::String":
                    hit = t.match(name + " now owns a String moved from " + maker + r"’s result\.",
                                  name + " gets a String from " + maker + r" \(moved\)\.",
                                  context=qualifier(b, i))
            if hit:
                b.record([origin, use, i], [hit], "call result moved to assignment target")
                return


def through(b,i,edit):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    ref = only(b.peers(e["at"],"ReferentWrite",p))
    result = checked(b,i)
    if ref is not None:
        if (p["projection"][:1]!=["deref"] or b.v[l]["immutable_ref"]
                or not b.v[l]["ref"] or b.events[ref]["successor"]!=e["successor"]):
            return
        if field_in_test(b, i, edit):
            return
    elif not p["projection"] or "deref" in p["projection"]:
        return
    for t in b.participants[l]:
        if t.m.role!="dot" or not on_site(b,i,t.m):
            continue
        name = access_name(b,i,t.m)
        if not name or name.lstrip("*")!=t.m.column:
            continue
        context = qualifier(b,i)
        if ref is not None:
            hit = t.match("[Tt]his assignment writes a new value to "+quote(name+"."),
                          quote(name+" is written here."),context=context)
        elif mut_required(b,t.m,p):
            root = name.partition(".")[0]
            hit = t.match("[Tt]his assignment changes "+quote(name+" and requires mut on "+root+"."),
                          "[Uu]pdate "+quote(name+" (requires mut on "+root+")."),context=context)
        else:
            continue
        if hit:
            # A write names the destination. The separate Move out of
            # the checked arithmetic tuple is not part of this receipt.
            b.record([i,ref],[hit],"store to exact projected place",via=(result,))
            return


def writes(b):
    for i in b.kind["Assignment"]:
        w = b.events[i]
        l = w["place"]["local"]
        if b.rows[i]["rule"] or not b.root(l) or b.reasons[i]:
            continue
        edit = written(b,i)
        if not edit:
            continue
        if any(k!=i and b.events[k]["place"]==w["place"] and written(b,k)==edit for k in b.defs[l]):
            continue
        if edit[-1]=="assign":
            new_string(b,i,edit)
            if not b.reasons[i]:
                receive_result(b,i,edit)
        if w["place"]["projection"]:
            through(b,i,edit)
