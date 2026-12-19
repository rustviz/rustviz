"""Direct uses of reference slots, including callers and individual edges.

A slot can change referent. A use of the current reference, the
last access to the caller's original value, and an edge discarding
liveness without an access are three separate observations.
"""
from rv3_contact import anchors, qualifier, lane
from rv3_observe import only, quote, LEND, READS
from rv3_paths import written_row, outcomes, check_path
from rv3_departures import routes


def edges(b, at):
    k, j = at
    block = b.blocks[k]
    return ([(u,v) for u,v in block["targets"] if not b.blocks[u]["cleanup"]
             and u not in block.get("invalid",())] if at == block["end"] else [(k,j+1)])


def peer(b, i, kind, *, branch=False):
    e = b.events[i]
    return only(j for j in b.peers(e["at"],kind,e["place"])
                if not branch or b.events[j]["successor"] == e["successor"])


def related_input(b, i):
    """Find the direct operand or use of the referent on this instruction."""
    e = b.events[i]
    return [j for j in b.peers(e["at"], READS | LEND | {"ReferentWrite", "CallResult", "Assignment"})
            if b.events[j]["place"]["local"] == e["place"]["local"]
            and (b.events[j]["k"] not in {"CallResult", "Assignment"}
                 or "deref" in b.events[j]["place"]["projection"])]


def paired_caller(b,i):
    j = peer(b,i,"CallerBoundary")
    if j is not None and not b.rows[j]["rule"] and b.v[b.events[j]["place"]["local"]]["arg"]:
        x = b.events[j]
        if not x.get("unused_entry") and edges(b,x["at"]) == [tuple(x["successor"])]:
            return j


def destination(b, i):
    """A reference copied to the actual input of a call."""
    e = b.events[i]
    write = only(b.peers(e["at"], "Assignment"))
    if write is None or e["k"] != "Copy" or not e["copy_type"] or e["place"]["projection"]:
        return
    stage = b.events[write]
    if stage["op"] != "Use" or stage["place"]["projection"]:
        return
    read = only(j for j in b.users[stage["place"]["local"]] if b.events[j]["k"] in READS | LEND)
    if read is None or b.definition(read) != write:
        return
    arg = b.events[read]
    if arg["op"] == "Call" and arg["ordinal"] > 0:
        from rv3_arguments import operator
        from rv3_calls import call
        c=call(b,read)
        if c and c.args.get(arg["ordinal"])==read and operator(b,c)=="+":
            return "+"
        callee = b.blocks[arg["at"][0]].get("callee")
        if callee:
            return callee.split("::")[-1]


def last(b,i):
    e = b.events[i]
    l = e["place"]["local"]
    if not b.v[l]["ref"] or e["place"]["projection"]:
        return
    j = paired_caller(b,i)
    accesses = related_input(b,i)
    if not accesses:
        return
    for t, label in anchors(b,l,("dot","call")):
        # On a reused column only the resolved binding dot can
        # identify this reference. A method glyph may inherit
        # the same words from a different or inaccessible dot.
        if (t.m.role == "call" and t.m.handle not in b.d.chosen
                and len(b.d.declared.get(t.m.handle, ())) > 1):
            continue
        if t.m.line != written_row(b,i) or not lane(b,i,t.m):
            continue
        name = quote(label)

        def seek(a,c):
            return t.match(a,c,context=qualifier(b,i))

        if j is not None:
            pair = seek("[Tt]his is the last direct use of the caller’s reference in "+name+r"\.",
                        "[Ll]ast direct use of parameter "+name+r"\.")
            if pair:
                b.record([i,j],[pair],"last access to parameter value")
                return
            ref = only(a for a in accesses if b.events[a]["k"] in LEND)
            if ref is not None:
                p = b.events[ref]["place"]["projection"]
                if p and p[0] == "deref":
                    pair = seek("[Tt]his reborrow is the last direct use of parameter "+name+r"\.",
                                "[Ll]ast direct use of "+name+r" for this reborrow\.")
                    end = seek("[Bb]y the end of this reborrow, the function has finished using parameter "
                               +name+r" directly\.",
                               "[Nn]o further direct use of "+name+r" once this reborrow ends\.")
                    if end:
                        b.record([j],[end],"last access to argument by reborrow")
                elif not p:
                    pair = seek("[Tt]his borrow is the last direct use of "+name+r"\.",
                                "[Ll]ast direct use of "+name+r" for this borrow\.")
                if pair:
                    b.record([i,j],[pair],"caller reference last use at borrow")
                    return
        for a in accesses:
            if (call := destination(b,a)):
                text = seek("[Tt]he copy passed to "+quote(call)+" is the last direct use of "+name+r"\.",
                            "[Ll]ast direct use of "+name+" for "+quote(call)+r"\.")
                if text:
                    b.record([i,j],[text],"last use by copy to named call")
                    return
        brief = "[Ll]ast direct use of "+name+r"\."
        result = (seek("[Tt]his is the last direct use of the reference in "+name+r"\.", brief)
                  or seek("[Tt]his is "+name+r"’s last direct use\.",brief)
                  or seek("[Tt]his is the last direct use of the current reference in "+name+r"\.",
                          "[Ll]ast direct use of the current reference in "+name+r"\."))
        if result:
            # The current slot still holds the caller's original
            # reference only when no store has replaced it.
            b.record([i,j if not b.defs[l] else None],[result],"last direct use of current reference")
            return


def unused(b,i):
    e = b.events[i]
    l = e["place"]["local"]
    if not b.v[l]["arg"] or not b.v[l]["ref"] or edges(b,e["at"]):
        return
    for t, label in anchors(b,l):
        if t.m.line != written_row(b,i) or not lane(b,i,t.m):
            continue
        name = quote(label)
        receipt = t.match("[Tt]his function returns without using the caller’s reference in "+name+r"\.",
                          "[Ll]eave "+name+r" unused\.",context=qualifier(b,i))
        if receipt:
            b.record([i],[receipt],"unused entry value at return")
            return


def no_later_use(b,i):
    e = b.events[i]
    l = e["place"]["local"]
    if (not b.v[l]["arg"] or not b.v[l]["ref"] or e["place"]["projection"]
            or edges(b,e["at"]) != [tuple(e["successor"])]
            or not outcomes(b,e["at"][0])):
        return
    for t,label in anchors(b,l):
        if t.m.line != written_row(b,i) or not lane(b,i,t.m):
            continue
        name = quote(label)
        receipt = t.match("[Nn]o further direct use of the reference parameter "+name+r" is needed\.",
                          "[Nn]o further direct use of "+name+r"\.",
                          context=qualifier(b,i,distinguish=True))
        if receipt:
            b.record([i],[receipt],"no direct parameter use after this edge")
            return


def branch(b,i):
    e = b.events[i]
    k, _ = e["at"]
    l = e["place"]["local"]
    blk = b.blocks[k]
    point = tuple(e["successor"])
    normal = set(edges(b,e["at"]))
    if (point not in normal or len(normal) < 2 or not b.v[l]["ref"]
            or e["at"] != blk["end"] or not blk.get("switch")):
        return
    caller = peer(b,i,"CallerBoundary",branch=True) if b.v[l]["arg"] else None
    line = written_row(b,i)
    nxt = point[0]
    for t, label in anchors(b,l,("dot","call")):
        m = t.m
        name = quote(label)
        if not lane(b,i,m,anchor=False):
            continue
        if m.line == line:
            def condition(mark, seq, start, length):
                prefix = seq[start][0]
                if prefix == "If this assert_eq! fails, ":
                    return (any(x[1] == "assert_eq" for x in b.site(i)["macros"])
                            and b.blocks[nxt].get("callee","").endswith("::assert_failed"))
                # The edge itself, not just a later use in its arm.
                return bool(prefix) and check_path(b,i,m,prefix,edge=nxt)

            receipt = t.match("[Tt]here are no more direct uses of the current reference in "+name+r"\.",
                              "[Nn]o more direct uses of the current reference in "+name+r"\.",
                              context=condition)
            if receipt:
                b.record([i,caller],[receipt],"direct use ends on this switch target")
                return
            if len(normal) == 2 and caller is not None:
                # Prove the other last direct access on the sibling
                # arm before accepting a single combined statement.
                other, = normal - {point}
                candidates = [j for j in b.kind["ReferenceLastUse"]
                              if b.events[j]["place"] == e["place"] and written_row(b,j) == line
                              and paired_caller(b,j) is not None
                              and related_input(b,j)
                              and any(test == k and selected == other[0] for _,_,test,selected,_
                                      in outcomes(b,b.events[j]["at"][0]))]
                other_use = only(candidates)
                if other_use is not None and not b.defs[l]:
                    receipt = t.match("[Tt]he function won’t use "+name+r" directly after either branch\.",
                                      "[Ll]ast direct use of "+name+r" on both paths\.",
                                      context=qualifier(b,i))
                    if receipt:
                        b.record([i,caller,other_use,paired_caller(b,other_use)],[receipt],
                                 "argument direct use ends on both arms")
                        return
        if caller is None:
            continue
        # A switch into an explicit return often uses the return's
        # row. It must be that very exit, not merely any later return.
        for origin in routes(b.d,b.raw).sources.values():
            if not origin or origin.line != m.line or origin.write[0] != nxt:
                continue
            if set(b.pred[point]) != {tuple(e["at"])}:
                continue
            receipt = t.match("[Nn]o further direct use of the reference parameter "+name+r" is needed\.",
                              "[Nn]o further direct use of "+name+r"\.",context=qualifier(b,i,origin))
            if receipt:
                b.record([i,caller],[receipt],"parameter endpoint at selected return",
                         rows={origin.line:"return selected by last access"})
                return


def boundaries(b):
    for i in b.kind["ReferenceBranch"]:
        if not b.rows[i]["rule"]:
            branch(b,i)
    for i in b.kind["ReferenceLastUse"]:
        if not b.rows[i]["rule"] and not b.reasons[i]:
            last(b,i)
    for i in b.kind["CallerBoundary"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        if b.events[i].get("unused_entry"):
            unused(b,i)
        else:
            no_later_use(b,i)
