"""Disjoint inputs to a tuple pattern, joined before or after construction.

The binding and its field read occur once. Each alternative still has
its own loss and its own receipt, identified by a checked condition.
"""
from rv3_borrows import erased
from rv3_link_destructure import Landing, alternatives, deliveries, parts, routed
from rv3_link_patterns import movement
from rv3_literals import projected, staged
from rv3_observe import LEND, READS, only
from rv3_receipts import binding_end
from rv3_transfers import noncopy, using


def named(b, a):
    e = b.events[a]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    pat = v.get("pattern")
    if (not pat or not v["user"] or v["copy_type"] or p["projection"] or v["arg"]
            or e.get("op") != "Use" or not b.root(l) or only(b.defs[l]) != a):
        return
    n = using(b, a)
    if n is None or not noncopy(b.events[n]) or b.events[n]["type"] != e["type"]:
        return
    definition = only(v["names"])
    x, y = b.site(a)["span"]
    if (not definition or definition["place"] != p or v["ty"] != erased(e["type"])
            or any(s["macros"] or s["span"] != [x, y] or s["callsite"] != [x, y]
                   for s in (b.site(a), definition["source"], v["source"]))
            or pat["macros"] or pat["span"] != pat["callsite"]
            or not pat["span"][0] <= x < y <= pat["span"][1]):
        return
    h = b.d.hir
    token = only(r for r in h["definition"] if r[4] == b.owner and r[:2] == (x, y))
    init = only(r for r in h["initializer"] if r[4] == b.owner and list(r[10:12]) == pat["span"]
                and r[6] <= r[10] < r[11] < r[0] < r[1] <= r[7])
    if token and token[-1] == definition["name"] and init:
        return Landing(n, (n, a), init, a)


def branches(b, q, pos):
    """One HIR member is itself a branch. Its private result feeds this member only."""
    j = q.operands[pos]
    e = b.events[j]
    p = e["place"]
    l = p["local"]
    span = q.members[pos]
    if (p["projection"] or not b.scratch(l) or not noncopy(e) or b.v[l]["copy_type"]
            or b.v[l]["ty"] != erased(e["type"]) or b.v[l]["source"]["span"] != span
            or only(i for i in b.users[l] if b.events[i]["k"] in READS | LEND) != j
            or len(b.defs[l]) < 2 or not alternatives(b, l, j, b.defs[l])):
        return
    legs = [r for r in b.d.hir["leg"] if r[4] == b.owner and list(r[7:9]) == span]
    if len(legs) != len(b.defs[l]) or len({r[5] for r in legs}) != 1:
        return
    paths = []
    for a in b.defs[l]:
        i = using(b, a)
        x, y = b.site(a)["span"]
        leg = only(r for r in legs if r[0] <= x < y <= r[1])
        if (not leg or b.site(a)["callsite"] != [x, y] or b.site(a)["macros"]
                or b.events[a]["place"] != p or b.events[a]["type"] != e["type"]
                or i is None or b.events[i]["type"] != e["type"]):
            return
        legs.remove(leg)
        paths.append((q, (i, a, j), [x, y]))
    return paths


def join(b, goal, items, pos, t, name):
    m = t.m
    x, y = b.site(goal.final)["span"]
    end = binding_end(b, goal.final, m.binding)
    if (not end or b.d.decls[m.binding] != goal.initializer[6:10]
            or not x <= m.binding.start < m.binding.stop <= y or m.line > end):
        return
    closing = None
    if m.line < end:
        closing = only(num for num, physical in b.d.physical.items() if physical == end)
        if not closing:
            return
    q = items[0]
    if (any(u.shape != q.shape or u.noun != q.noun for u in items)
            or q.shape["kind"] != "tuple"
            or b.events[goal.read]["place"]["projection"] != [dict(field=pos)]):
        return
    desc = projected(b, q, goal.read, q.noun)
    edge = desc and movement(b, q, goal.read, t, name, desc)
    if not edge:
        return
    inner = len(items) == 1
    if inner:
        paths = branches(b, q, pos)
    else:
        paths = [(u, staged(b, u, pos), u.members[pos]) for u in items]
    if not paths or not all(route for _, route, _ in paths):
        return
    proofs = [routed(b, u, goal, [goal], t, name, route, operand,
                     conditional=True, closing=closing, inner=inner) for u, route, operand in paths]
    if not all(proofs):
        return
    heads = {t.words[0][hits[-1][1][0]][0] for _, hits in proofs}
    starts = {hits[0][0] for _, hits in proofs}
    if len(heads) != len(paths) or len(starts) != len(paths) or "On this path, " in heads:
        return
    events = [j for seq, _ in proofs for j in seq]
    # Only the read of a shared input may be common to two definitions.
    if len(set(events)) != 2 * len(paths) + len(items):
        return
    citations = [hit for _, hits in proofs for hit in hits]
    reason = "tuple field with a conditional input" if inner else "pattern receiving alternative tuples"
    before = len(b.conclusions)
    b.record([*events, *goal.steps], citations + edge, reason, via=[u.event for u in items])
    if len(b.conclusions) > before:
        return [(u, [*steps, *goal.steps], hits + edge) for (u, _, _), (steps, hits) in zip(paths, proofs)]


def complete(b, fields):
    # Like unpack, require independent evidence placing and removing
    # *every* member, with no filler inferred from the tuple's type.
    q = fields[0][0]
    if len(fields) != q.shape["arity"] or len(q.operands) != len(fields):
        return
    events = [j for _, seq, _ in fields for j in seq]
    if (len(events) != len(set(events)) or not set(q.operands.values()) <= set(events)
            or len({hits[2][0] for _, _, hits in fields}) != len(fields)):
        return
    citations = [hit for _, _, hits in fields for hit in hits]
    b.record([q.event], citations, "all members of this incoming tuple placed and removed", via=events)


def joins(b):
    groups = {}
    for a in b.kind["Assignment"]:
        p = b.events[a]["place"]
        if not b.v[p["local"]].get("pattern") or not (goal := named(b, a)):
            continue
        group = parts(b, goal)
        if group:
            for t, name in deliveries(b, goal):
                if result := join(b, goal, *group, t, name):
                    if len(group[0]) > 1:
                        for part in result:
                            groups.setdefault(part[0].event, []).append(part)
                    break
    for fields in groups.values():
        complete(b, fields)
