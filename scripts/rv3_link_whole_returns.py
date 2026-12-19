"""A whole binding moves into the actual result place of this body.

A generic value is still a value if drop glue is possible. A statement
about a resource needs drop evidence. In a closure, the binding span can
include 'mut' and the HIR use still resolves to just the identifier.
"""
from rv3_borrows import erased
from rv3_contact import anchors, column, on_site
from rv3_departures import routes
from rv3_link_branch_products import condition
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import noncopy, using


def output(b, i):
    e = b.events[i]
    out = b.v[0]
    if (b.raw["kind"] not in ("Fn", "Closure") or e["place"] != dict(local=0, projection=[])
            or e["k"] != "Assignment" or e["successor"] is not None or out["copy_type"]
            or out["ref"] or out["ty"] != erased(e["type"])):
        return
    n = using(b, i)
    if n is None:
        return
    r = b.events[n]
    l = r["place"]["local"]
    v = b.v[l]
    s = b.site(i)
    if (not noncopy(r) or not b.root(l) or r["place"]["projection"] or r["fields"]
            or v["guard_ref"] or v["ref"] or v["copy_type"] or v["ty"] != out["ty"]
            or r["type"] != e["type"] or r["repr"] != e["repr"]
            or r["repr"]["glue"] != v["needs_drop"] or out["needs_drop"] != v["needs_drop"]
            or b.site(n) != s or s["macros"] or s["lowering"] or s["callsite"] != s["span"]):
        return
    if b.raw["kind"] == "Closure":
        head = b.raw["source"]
        a, z = head["span"]
        if (head["macros"] or head["callsite"] != head["span"]
                or not only(c for c in b.d.hir["closure"] if c[0] == a
                            and z <= s["span"][0] < s["span"][1] <= c[1])):
            return
    if only(j for j in b.users[l] if b.events[j]["k"] == "Move" and b.site(j) == s) == n:
        return n


def origin(b, n, m, key):
    """Check the definition, the use and the source column's actual token."""
    span = tuple(b.site(n)["span"])
    u = only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == span)
    h = m.endpoints[0]
    if (not u or span not in b.d.tokens.get(h, ()) or u[-1] != key.name or b.source(n) != key.name
            or not key.start <= u[5] < u[6] <= key.stop or (u[5], u[6]) not in b.d.tokens[h]
            or not only(d for d in b.d.hir["definition"] if d[4] == b.owner and d[:2] == u[5:7]
                        and d[-1] == key.name)):
        return
    debug = only(q for q in b.v[key.local]["names"] if q["place"] == b.events[n]["place"])
    if (not debug or debug["name"] != key.name or debug["source"]["macros"]
            or debug["source"]["span"] != debug["source"]["callsite"]):
        return
    a, z = debug["source"]["span"]
    if not a <= key.start < key.stop <= z:
        return
    editable = only(r for r in b.d.hir["editable"] if r[:2] == u[5:7])
    if not editable:
        return
    if (key.start, key.stop) != u[5:7]:
        if (b.raw["kind"] != "Closure" or not editable[4] or u[6] != key.stop
                or [key.start, key.stop] != [a, z] or b.d.source[a:u[5]].strip() != b"mut"):
            return
    return bool(editable[4])


def located(b, n, m):
    if b.raw["kind"] != "Closure":
        return dot(b, n, m)
    # Closure locals have their own MIR body. The enclosing item
    # supplies the branch labels, even on a return from this closure.
    if (m.role != "dot" or m.line != m.end or m.endpoints != (m.handle, None)
            or m.line != written_row(b, n) or b.owner not in b.d.bodies):
        return False
    a, z = b.site(n)["span"]
    scope = only(r for r in b.d.hir["body"] if r[4] == b.body and r[0] <= a < z <= r[1])
    if not scope:
        return False
    owner = routes(b.d, b.d.bodies[b.owner])
    legs = {s.lane for s, _ in b.d.strokes if s.role == "branch_line" and s.lane
            and s.handle == m.handle and s.line <= m.line <= s.end and owner.lane(s, (a, z))}
    return (legs == ({m.lane} if m.lane else set()) and owner.lane(m, (a, z))
            and all((leg := b.d.legs.get((b.owner, label)))
                    and scope[0] <= leg[0] <= a < z <= leg[1] <= scope[1]
                    for label in m.lane.split("/") if label))


def arm_binding(b, n, t, hit, path):
    """The source is created and returned in a single pattern arm.
    Its loss follows the arm heading on the very same dot.
    """
    key = t.m.binding
    p = b.v[key.local].get("pattern")
    i = only(b.defs[key.local])
    if (not path or not p or p["macros"] or p["span"] != p["callsite"]
            or not p["span"][0] <= key.start < key.stop <= p["span"][1]
            or i is None or b.events[i]["place"] != b.events[n]["place"] or not b.reaches(i, n)
            or not only(r for r in b.d.hir["leg"] if r[4] == b.owner and r[-1] == "match"
                        and list(r[11:13]) == p["span"] and list(r[:2]) == b.site(n)["span"])):
        return False
    return (condition(b, n, t.m, path)
            and all(start > 0 and seq[0][0] == path and not any(cue for cue, _ in seq[1:start+width])
                    for seq, (start, width) in zip(t.words, hit[1:], strict=True)))


def evidence(b, n):
    e = b.events[n]
    l = e["place"]["local"]
    for a in b.overlays[0, l]:
        ar = a.m
        if (ar.role != "arrow" or ar.line != ar.end or ar.endpoints[1] is not None
                or ar.symbols[1] != "caller" or not on_site(b, n, ar)
                or not (name := column(b, l, ar, 0)) or ar.symbols[0].partition("@")[0] != name):
            continue
        key = b.binding(ar, ar.endpoints[0])
        mutable = origin(b, n, ar, key)
        if mutable is None:
            continue
        # Identical return arrows from the same binding on one row
        # require a further occurrence discriminator.
        if any(k != n and b.events[k]["k"] == "Move" and on_site(b, k, ar)
               and b.events[k]["place"] == e["place"] for k in b.users[l]):
            continue

        def context(m, seq, start, width):
            head = seq[start][0]
            return (head != "On this path, " and not any(h for h, _ in seq[start+1:start+width])
                    and condition(b, n, m, head))

        text = "[Mm]ove from " + quote(name + " to the return value.")
        move = a.match(text, text, context=context)
        path = agreement(a, move)
        if path is None:
            continue
        for t, src in anchors(b, l):
            m = t.m
            if (src != name or m.symbols[0] != ar.symbols[0] or m.handle != ar.endpoints[0] or m.binding != key or not located(b, n, m)
                    or ar.lane and ar.lane != m.lane):
                continue
            full = " until you assign it a new value" if mutable else ""
            brief = " until reassigned" if mutable else ""
            for term in ("value", "resource"):
                if term == "resource" and not e["repr"]["glue"]:
                    continue
                state = t.match([quote(f"{name}’s {term} has moved."),
                                 quote(f"You can’t use {name}{full}.")],
                                [quote(name + " moved."), quote(f"Unusable{brief}.")],
                                context=context)
                loss = agreement(t, state)
                if loss == path or loss == "" and arm_binding(b, n, t, state, path):
                    return [move, state]


def whole_returns(b):
    for i in b.defs[0]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        n = output(b, i)
        if n is not None and (proof := evidence(b, n)):
            b.record([n, i], proof, "whole value returned with explicit source loss")
