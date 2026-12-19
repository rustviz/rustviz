"""Receipts for a closure or async block bound by a let.

An opening-row dot may describe what the binding holds at the end of
the declaration. Check the explicit line in both styles. This says
nothing about which inputs the environment takes or when it runs.
"""
from bisect import bisect_right

from rv3_borrows import erased
from rv3_contact import anchors, on_site
from rv3_link_initializers import destination
from rv3_observe import READS, only, quote
from rv3_receipts import inputs


def frame(b, i, decl):
    e = b.events[i]
    shape = e["aggregate"]
    l = e["place"]["local"]
    ty = b.v[l]["ty"]
    a, z, line, last = decl[:4]
    if (ty != erased(e["type"]) or only(h for h in b.d.hir["closure"] if h[:2] == (a, z)) != decl[:4]
            or b.site(i)["line"] != line or bisect_right(b.d.offs, a) != line
            or bisect_right(b.d.offs, z-1) != last):
        return
    # The receiver's source covers the closure body. The child's own
    # source covers just its header. Both have to select the same child.
    child = only(raw for raw in b.d.bodies.values() if raw["kind"] == "Closure"
                 and len(raw["vars"]) > 1 and raw["source"]["span"][0] == a
                 and raw["vars"][1]["source"]["span"] == [a, z])
    if not child:
        return
    receiver = child["vars"][1]
    header = child["source"]
    x, y = header["span"]
    prefix = ("&" if receiver["immutable_ref"] else "&mut ") if receiver["ref"] else ""
    if (not receiver["arg"] or receiver["ty"] != prefix + ty or not a == x < y <= z
            or header["macros"] or header["span"] != header["callsite"] or header["line"] != line):
        return
    if shape:
        parts = inputs(b, i)
        if (shape["kind"] != "closure" or shape.get("owner") != child["body"]
                or not ty.startswith("{closure@") or parts is None or len(parts) != shape["arity"]
                or any(b.events[n]["k"] == "Move" and not b.events[n]["move_out"]
                       or b.events[n]["k"] == "Copy" and (not b.events[n]["copy_type"] or b.events[n]["move_out"])
                       for n in parts.values())):
            return
        return "closure", list(parts.values())
    # Async blocks have no closure operand map. Require a noncapturing
    # block, the actual async keyword and the separate resume argument.
    if (not ty.startswith("{async block@") or b.d.source[x:y] != b"async" or prefix
            or len(child["vars"]) < 3 or list(b.peers(e["at"], READS))):
        return
    resume = child["vars"][2]
    if resume["arg"] and resume["ty"] == "std::future::ResumeTy":
        return "future", []


def binding(b, i):
    e = b.events[i]
    l = e["place"]["local"]
    site = b.site(i)
    pat = b.v[l].get("pattern")
    if (e["op"] != "Aggregate" or e["place"]["projection"] or e["fields"] or e["unsize_slice"]
            or not b.root(l) or not b.v[l]["user"] or only(b.defs[l]) != i
            or not pat or pat["macros"] or pat["span"] != pat["callsite"]
            or site["macros"] or site["span"] != site["callsite"]):
        return
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and list(h[:2]) == site["span"]
                and list(h[10:12]) == pat["span"] and h[6] <= h[10] < h[11] < h[0] < h[1] <= h[7])
    if (decl and decl[2] == decl[8] == decl[12] and decl[3] <= decl[9]
            and bisect_right(b.d.offs, decl[7]-1) == decl[9]):
        return decl


def closure_receipts(b):
    for i in b.kind["Assignment"]:
        if b.reasons[i] or b.rows[i]["rule"] or not (decl := binding(b, i)):
            continue
        made = frame(b, i, decl)
        if not made:
            continue
        what, via = made
        l = b.events[i]["place"]["local"]
        last = only(label for label, row in b.d.physical.items() if row == decl[9])
        if last is None:
            continue
        for t, label in anchors(b, l):
            m = t.m
            if (m.lane or not on_site(b, i, m) or not destination(b, l, t, decl)
                    or (m.binding.start, m.binding.stop) not in b.d.tokens.get(m.handle, ())):
                continue
            if decl[9] > m.line:
                full = brief = quote(f"{label} holds a {what} once the let ends on L{last}.")
            elif what == "future" and decl[9] == m.line:
                full, brief = quote(f"{label} now holds a future."), quote(f"{label} holds a future.")
            else:
                continue
            hit = t.match(full, brief, context=lambda m, seq, j, w: not seq[j][0] and seq.count(seq[j]) == 1)
            if hit:
                b.record([i], [hit], what + " received at completion of let", via=via)
                break
