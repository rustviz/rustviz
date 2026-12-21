"""A named value delivered to a binding through two nested products.

The source identifies the destination and its dot identifies the source.
The extraction has to give the complete field path. A successful pattern
alone would not justify an unconditional statement on the earlier dot.
"""
from rv3_borrows import erased
from rv3_contact import column
from rv3_link_patterns import binding, constructor, origin, path_to
from rv3_link_payloads import agreement
from rv3_link_tuple_paths import fields, selected, visible
from rv3_link_updates import dot
from rv3_literals import literal, staged
from rv3_observe import only
from rv3_transfers import noncopy, using


def route(b, write):
    n = using(b, write)
    if n is None or not noncopy(b.events[n]) or b.site(n) != b.site(write):
        return
    e = b.events[n]
    slot = b.events[write]["place"]
    l = slot["local"]
    if (not b.root(l) or b.v[l]["guard_ref"] or slot["projection"] or only(b.defs[l]) != write
            or not b.v[l]["ty"] == erased(e["type"]) == erased(b.events[write]["type"])
            or len(e["fields"]) != 2 or not b.scratch(e["place"]["local"])):
        return
    k = only(b.defs[e["place"]["local"]])
    top = literal(b, k) if k is not None else None
    if not top or top.shape["kind"] != "tuple" or top.shape["arity"] != 2:
        return
    path = fields(b, top, n)
    if (not path or len(path) != 2 or not all(x.isdecimal() for x in path)
            or not selected(b, top, n, path) or not path_to(b, k, n)):
        return
    pos, slot = map(int, path)
    into = top.operands[pos]
    j = b.definition(into)
    if j is None or not path_to(b, j, into):
        return
    inner = literal(b, j) or constructor(b, j)
    if (not inner or inner.shape["kind"] not in ("tuple", "struct") or slot not in inner.operands
            or b.events[inner.operands[slot]]["type"] != e["type"] or b.site(j)["span"] != top.members[pos]):
        return
    steps = staged(b, inner, slot)
    if (not steps or not all(noncopy(b.events[y]) for y in (steps[0], steps[2]))
            or b.events[steps[0]]["type"] != e["type"] or not path_to(b, steps[1], j)):
        return
    return top, inner, path, steps, into, n


def receipts(b, write, top, inner, path, steps, into, n):
    slot = int(path[1])
    for t, name in binding(b, top, n, write):
        key = t.m.binding
        if (key.name != name or not dot(b, write, t.m) or t.m.lane or key.body != b.body
                or (key.start, key.stop) not in b.d.tokens[t.m.handle]
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(r for r in b.d.hir["definition"] if r[4] == b.owner
                            and r[:2] == (key.start, key.stop) and r[-1] == name)):
            continue
        extraction = only(visible(b, top, n, path, t, name))
        citations = only(origin(b, inner, slot, steps, t, name, n))
        if not extraction or not citations:
            continue
        loss, send, receive = citations
        s = b.by_target[loss[0]]
        m = s.m
        src = m.binding
        token = tuple(inner.members[slot])
        if (not src or src.body != b.body or m.lane or m.symbols[1] or src.local == key.local
                or column(b, src.local, m) != src.name or src.name != m.symbols[0].partition("@")[0]
                or not {token, (src.start, src.stop)} <= b.d.tokens[m.handle]
                or b.d.by_definition.get((b.body, src.start, src.stop)) != src
                or not only(u for u in b.d.hir["use"] if u[4:7] == (b.owner, src.start, src.stop)
                            and u[:2] == token and u[-1] == src.name)
                or not all(dot(b, i, m) for i in (*steps, inner.event, into, top.event))):
            continue
        if any(agreement(b.by_target[ref[0]], ref) != "" for ref in citations + extraction):
            continue
        if (send[0] == loss[0] and receive[0] == t.target
                and all(z == k+w for (k, w), (z, _) in zip(loss[1:], send[1:], strict=True))):
            yield citations + extraction


def nested_deliveries(b):
    for w in b.kind["Assignment"]:
        if b.events[w]["op"] != "Use":
            continue
        link = route(b, w)
        if not link:
            continue
        top, inner, _, steps, into, n = link
        if any(b.rows[x]["rule"] or b.reasons[x] for x in steps):
            continue
        hits = only(receipts(b, w, *link))
        if hits:
            b.record(steps, hits, "value delivered through nested fields to its binding",
                     via=[inner.event, into, top.event, n, w])
