"""Individually identified inputs of alternative tuple values.

An arm can produce a fresh call result in the same position that
another arm fills with a moved binding. Check the two routes separately.
The write after the join needs every incoming field. Constructing the
tuple within one arm needs every position of that particular tuple.
"""
from collections import defaultdict

from rv3_calls import call
from rv3_contact import on_site, qualifier
from rv3_link_arguments import writer
from rv3_link_branch_products import record
from rv3_link_destructure import deliveries, landing, ordered, parts, routed
from rv3_link_joins import named
from rv3_link_nested import ordinary
from rv3_link_offers import member
from rv3_link_patterns import movement
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_literals import projected, staged
from rv3_observe import only, quote
from rv3_receipts import binding_end


def inside(b, goal, q):
    """Resolve the path of the tuple literal itself, including nested else-if."""
    a, z = goal.initializer[:2]
    x, y = b.site(q.event)["span"]
    legs = sorted((h for h in b.d.hir["leg"] if h[4] == b.owner
                   and a <= h[7] <= h[0] <= x < y <= h[1] <= h[8] <= z),
                  key=lambda h: h[7])
    if (legs and legs[0][7:9] == (a, z) and len({h[5] for h in legs}) == len(legs)
            and all(u[0] <= v[7] < v[8] <= u[1] for u, v in zip(legs, legs[1:]))):
        return tuple(f"{h[5]}.{h[6]}" for h in legs)


def source_dot(b, i, m, legs):
    # A segment ending on the operand row can start above the match arm.
    # Verify the dot itself at that row and recover its entire visible lane.
    if (m.role != "dot" or m.line != m.end or m.endpoints != (m.handle, None)
            or not on_site(b, i, m)):
        return False
    visible = {s.lane for s, _ in b.d.strokes if s.handle == m.handle and s.role == "branch_line"
               and s.line <= m.line <= s.end and s.lane and s.lane.split("/")[-1] in legs}
    if visible:
        return visible == {m.lane} and tuple(m.lane.split("/")) == legs
    return not m.lane and dot(b, i, m)


def distinct(refs):
    return len({(i, tuple(left), tuple(right)) for i, left, right in refs}) == len(refs)


def prepared(b, q, pos, goal, ends, t, name, i):
    """A call's output is prepared, then assigned to this particular binding."""
    c = call(b, i)
    j = q.operands[pos]
    if (not ordinary(b, c) or c.result != i or not dot(b, i, t.m) or not dot(b, j, t.m)
            or b.events[i]["callee"] != c.block["callee"]):
        return
    fn = c.target()
    test = qualifier(b, i, distinguish=True)
    ready = t.match([quote(f"this prepares the result of {fn} in a temporary."),
                     quote(f"The assignment to {name} uses that value.")],
                    quote(f"the result of {fn} prepared in a temporary for {name}."), context=test)
    receipt = t.match(quote(f"{name} receives the result of {fn}."),
                      quote(f"store the result of {fn} in {name}."), context=test)
    cue = agreement(t, ready)
    if (cue and cue != "On this path, " and cue == agreement(t, receipt)
            and all(ordered(b, goal, ends, t, hit) for hit in (ready, receipt))):
        return [i, j], [ready, receipt], cue


def route(b, q, pos, goal, ends, t, name, closing, legs):
    j = q.operands[pos]
    span = q.members[pos]
    i = writer(b, j, span)
    if (i is None or b.site(j) != b.site(q.event) or b.events[j]["fields"]
            or member(b, q.event, j) != tuple(span) or not b.scratch(b.events[j]["place"]["local"])):
        return
    if b.events[i]["k"] == "CallResult":
        if not closing:
            return prepared(b, q, pos, goal, ends, t, name, i)
        return
    step = staged(b, q, pos)
    if not step or step[1] != i or b.site(step[0]) != b.site(i):
        return
    proof = routed(b, q, goal, ends, t, name, step, span, conditional=True, closing=closing)
    if proof:
        ids, hits = proof
        origin = b.by_target[hits[0][0]]
        cue = agreement(origin, hits[0])
        if (cue and cue != "On this path, " and cue == agreement(t, hits[-1])
                and source_dot(b, step[0], origin.m, legs) and agreement(origin, hits[1]) is not None):
            return ids, hits, cue


def incoming(b, goal, ends, items, pos, t, name, binding):
    q = items[0]
    if (not dot(b, goal.final, t.m) or q.shape["kind"] != "tuple"
            or any(u.shape != q.shape or u.noun != q.noun for u in items)
            or b.events[goal.read]["place"]["projection"] != [dict(field=pos)]):
        return
    closing = None
    edge = []
    if binding:
        m = t.m
        x, y = b.site(goal.final)["span"]
        end = binding_end(b, goal.final, m.binding)
        if (not end or b.d.decls.get(m.binding) != goal.initializer[6:10]
                or not x <= m.binding.start < m.binding.stop <= y or m.line > end):
            return
        if m.line < end:
            closing = only(num for num, physical in b.d.physical.items() if physical == end)
            if not closing:
                return
        desc = projected(b, q, goal.read, q.noun)
        edge = desc and movement(b, q, goal.read, t, name, desc)
        if not edge:
            return
    paths = []
    seen = set()
    for u in items:
        legs = inside(b, goal, u)
        if not legs or legs in seen:
            return
        seen.add(legs)
        hit = route(b, u, pos, goal, ends, t, name, closing, legs)
        if hit:
            ids, refs, cue = hit
            paths.append((u, ids, refs, cue))
    if paths and len({path[-1] for path in paths}) == len(paths):
        return paths, edge


def arm_fields(b):
    if not any("temporary for " in t.m.words[1] for t in b.target):
        return
    hidden = [a for i in b.kind["Assignment"] if (a := landing(b, i))]
    bindings = [a for i in b.kind["Assignment"] if (a := named(b, i))]
    packets = defaultdict(dict)
    for goal in [*hidden, *bindings]:
        group = parts(b, goal)
        if not group or len(group[0]) < 2:
            continue
        items, pos = group
        binding = goal in bindings
        ends = [goal] if binding else hidden
        proof = only(p for t, name in deliveries(b, goal)
                     if (p := incoming(b, goal, ends, items, pos, t, name, binding)))
        if not proof:
            continue
        paths, edge = proof
        sources = [i for _, ids, _, _ in paths for i in ids]
        cited = [hit for _, _, refs, _ in paths for hit in refs]
        if len(set(sources)) != len(sources) or not distinct(cited):
            continue
        complete = len(paths) == len(items)
        for u, ids, refs, _ in paths:
            if record(b, ids, refs + edge, "operand delivered by a specific tuple arm", [u.event, *goal.steps]):
                packets[u.event][pos] = ids, refs + edge, goal
            else:
                complete = False
        if complete:
            record(b, goal.steps, cited + edge, "field received from every tuple arm",
                   [*sources, *(u.event for u in items)])
    for i, group in packets.items():
        shape = b.events[i]["aggregate"]
        if shape["constants"] or set(group) != set(range(shape["arity"])):
            continue
        support = [j for ids, _, goal in group.values() for j in [*ids, *goal.steps]]
        refs = [hit for _, hits, _ in group.values() for hit in hits]
        if len(set(support)) == len(support) and distinct(refs):
            record(b, [i], refs, "every field of this arm placed in the tuple", support)
