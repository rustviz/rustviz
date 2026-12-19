"""Identify fresh call results supplied to a temporary product.

The result arrows can say make twice on one row. The arrow endpoint
must be this aggregate, and its stated field must contain this exact
HIR call. A bare function glyph instead needs a unique application.
"""
from rv3_arguments import sole
from rv3_borrows import erased, mut_required
from rv3_calls import call, logo
from rv3_contact import access_name, anchors, on_site, resolved_use
from rv3_link_arguments import receipt
from rv3_link_nested import endpoint, ordinary
from rv3_link_patterns import path_to
from rv3_literals import Product, literal, location, staged
from rv3_observe import READS, only, quote
from rv3_products import element
from rv3_receipts import inputs
from rv3_transfers import arrow_phrase, noncopy


def product(b, i):
    q = literal(b, i)
    if q:
        if q.shape["kind"] == "array":
            return
        if (q.shape["arity"] != b.v[q.local].get("product_fields")
                or b.site(i)["span"] != b.site(i)["callsite"]):
            return
        if q.shape["kind"] == "tuple" and any(q.members[k-1][1] >= q.members[k][0]
                                              for k in range(1, len(q.members))):
            return
        return q
    # In tuples containing references the tuple local omits reference
    # lifetimes, while MIR operand types carry numbered NLL regions.
    # Reconstruct the entire tuple from its operand types in slot order.
    e = b.events[i]
    shape = e["aggregate"]
    l = e["place"]["local"]
    site = b.site(i)
    if (not shape or shape["kind"] != "tuple" or shape["arity"] < 2 or shape["constants"]
            or not b.scratch(l) or e["place"]["projection"] or only(b.defs[l]) != i
            or site["macros"] or site["span"] != site["callsite"]
            or b.v[l]["source"]["span"] != site["span"] or b.v[l].get("product_fields") != shape["arity"]):
        return
    ops = inputs(b, i)
    if not ops:
        return
    ty = "(" + ", ".join(erased(b.events[ops[k]]["type"]) for k in range(len(ops))) + ")"
    if "&" not in ty or erased(e["type"]) != ty or ty != b.v[l]["ty"]:
        return
    expr = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and list(h[:2]) == site["span"])
    if not expr or expr[6:] != ("tuple", len(ops)):
        return
    members = {}
    for h in b.d.hir["member_expr"]:
        if h[4:6] == expr[4:6]:
            k = h[6]
            if k not in ops or k in members or not expr[0] < h[0] < h[1] < expr[1]:
                return
            members[k] = list(h[:2])
    if members.keys() == ops.keys() and all(members[k][1] < members[k+1][0] for k in range(len(ops)-1)):
        return Product(i, l, shape, ops, members, "a temporary tuple")


def destination(b, t, q):
    m = t.m
    if not location(b, t, q.local, 1) or not on_site(b, q.event, m):
        return False
    h = m.endpoints[1]
    key = b.d.temp_bindings[h]
    return (b.binding(m, h) == key and m.symbols[1].partition("@")[0] == b.d.columns.get(h)
            and [key.start, key.stop] == b.site(q.event)["span"] and m.line == key.line)


def carrier(b, t, q, c):
    m = t.m
    if (m.lane or m.endpoints[0] or m.symbols[0] != c.target() or not on_site(b, c.result, m)
            or not on_site(b, q.event, m)):
        return
    if m.role == "fn":
        return m.endpoints == (None, None) and endpoint(b, c, m) == [c.result]
    if not destination(b, t, q):
        return
    # The arrow names its function but has no handle of its own.
    return any(u.m.endpoints == m.endpoints and u.m.lane == m.lane and u.m.end == m.line
               and u.m.symbols == m.symbols and logo(c, u.m) for u in b.lines[m.line])


def result(b, q, pos, n):
    read = b.events[n]
    l = read["place"]["local"]
    i = b.definition(n)
    if (i is None or b.events[i]["k"] != "CallResult" or not b.scratch(l)
            or only(b.defs[l]) != i or sole(b, i, READS) != n or not path_to(b, i, n)
            or read["k"] != "Move" or not read["move_out"] or read["place"]["projection"]
            or read["type"] != b.events[i]["type"] or erased(read["type"]) != b.v[l]["ty"]
            or read["copy_type"] != b.v[l]["copy_type"] or b.site(i)["span"] != q.members[pos]):
        return
    c = call(b, i)
    if not ordinary(b, c) or c.result != i:
        return
    goal = element(q.shape, pos, "a temporary")
    if not goal:
        return
    verb, noun = ("copies", "Copy") if read["copy_type"] else ("moves", "Move")
    tail = quote(c.target() + "’s result to " + goal + ".")
    for t in b.lines[c.written[8]]:
        if t.m.role not in ("arrow", "fn") or not carrier(b, t, q, c):
            continue
        hit = receipt(b, t, n, "[Tt]his " + verb + " " + tail, noun + " from " + tail)
        if hit and not t.words[0][hit[1][0]][0]:
            ids = [k for k in (i, n) if not b.rows[k]["rule"] and not b.reasons[k]]
            if ids:
                b.record(ids, [hit], "fresh result supplied to a temporary field",
                         via=[q.event, i, n], unbound="fn")
            return


def numbered(b, q, pos, n):
    """The fourth and later fields use 'in' with a one-based number."""
    route = staged(b, q, pos)
    if not route or q.shape["kind"] != "tuple" or pos < 3:
        return
    r, write, sent = route
    e = b.events[r]
    l = e["place"]["local"]
    if (sent != n or not noncopy(e) or not noncopy(b.events[sent]) or e["place"]["projection"]
            or not b.root(l) or not resolved_use(b, l, q.members[pos], True)
            or not path_to(b, write, sent) or b.v[l]["ty"] != erased(e["type"])):
        return
    goal = element(q.shape, pos, q.noun)
    for t in b.overlays[1, q.local]:
        if not destination(b, t, q) or not on_site(b, r, t.m) or not (name := access_name(b, r, t.m, 0)):
            continue
        edge = receipt(b, t, r, *arrow_phrase(b, r, name, goal))
        if not edge or t.m.lane or t.words[0][edge[1][0]][0]:
            continue
        for u, src in anchors(b, l):
            m = u.m
            if (src != name or m.lane != t.m.lane or m.handle != t.m.endpoints[0] or not on_site(b, r, m)
                    or m.endpoints != (m.handle, None) or m.end != m.line):
                continue
            suffix = " until reassigned" if mut_required(b, m, e["place"]) else ""
            loss = receipt(b, u, r,
                           [quote(f"{name} moves to {goal}."), quote(f"You can’t use {name}{suffix}.")],
                           [quote(f"{name} moved to {goal}."), quote(f"Unusable{suffix}.")])
            if loss and all(seq[j][0] == other[k][0] for seq, (j, _), other, (k, _)
                            in zip(t.words, edge[1:], u.words, loss[1:], strict=True)):
                ids = [i for i in route if not b.rows[i]["rule"] and not b.reasons[i]]
                if ids:
                    b.record(ids, [edge, loss], "named input moved to numbered temporary field",
                             via=[q.event, *route])
                return


def literal_inputs(b):
    for i in b.kind["Assignment"]:
        e = b.events[i]
        if e["op"] != "Aggregate" or not e.get("aggregate"):
            continue
        q = product(b, i)
        if not q:
            continue
        a, z = b.site(i)["span"]
        if any(owner == b.owner and leg[0] <= a < z <= leg[1]
               for (owner, _), leg in b.d.legs.items()):
            continue
        for pos, n in q.operands.items():
            if not b.rows[n]["rule"] and not b.reasons[n]:
                result(b, q, pos, n)
                if not b.reasons[n] and pos >= 3:
                    numbered(b, q, pos, n)
