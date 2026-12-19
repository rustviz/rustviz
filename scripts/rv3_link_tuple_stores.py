"""A temporary tuple whose complete set of field stores is visible.

Require either explicit moves into the numbered fields of this tuple
or a separate temporary and assignment receipt for every position of
one destructuring assignment. No unnamed or constant slots by omission.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import access_name, on_site, qualifier, resolved_use
from rv3_link_branch_products import record
from rv3_link_destructure import deliveries, landing, parts, staging
from rv3_link_literal_inputs import destination, product
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_literals import staged
from rv3_observe import only
from rv3_paths import check_path
from rv3_products import element
from rv3_transfers import arrow_phrase, consequence, noncopy


def complete(b, n):
    e = b.events[n]
    shape = e.get("aggregate")
    if (not shape or shape["kind"] != "tuple" or shape["arity"] < 2 or shape["constants"]
            or not e["repr"]["glue"] or e["fields"] or e["successor"] or e["unsize_slice"]):
        return
    q = product(b, n)
    if not q or not b.v[q.local]["needs_drop"] or b.v[q.local]["source"] != b.site(n):
        return
    types = []
    for pos in range(len(q.operands)):
        j = q.operands[pos]
        r = b.events[j]
        d = b.definition(j)
        if (not noncopy(r) or r["fields"] or b.site(j) != b.site(n) or d is None
                or sole(b, d) != j or not path_to(b, d, j) or b.events[d]["type"] != r["type"]
                or b.site(d)["span"] != q.members[pos] or b.site(d)["callsite"] != q.members[pos]
                or b.site(d)["macros"] or b.v[r["place"]["local"]]["copy_type"]
                or erased(r["type"]) != b.v[r["place"]["local"]]["ty"]):
            return
        types.append(erased(r["type"]))
    if "(" + ", ".join(types) + ")" == erased(e["type"]) == b.v[q.local]["ty"]:
        return q


def owner(b, q, hit):
    t = b.by_target[hit[0]]
    m = t.m
    cue = agreement(t, hit)
    if (cue is not None and cue != "On this path, " and dot(b, q.event, m)
            and m.binding and b.binding(m, m.handle) == m.binding
            and m.symbols[0].partition("@")[0] == m.column and not m.symbols[1]
            and check_path(b, q.event, m, cue)):
        return cue


def arrow(b, q, pos):
    route = staged(b, q, pos)
    if not route:
        return
    i, a, j = route
    r = b.events[i]
    l = r["place"]["local"]
    if (r["place"]["projection"] or r["fields"] or not noncopy(r) or not b.root(l)
            or b.v[l]["copy_type"] or b.v[l]["ty"] != erased(r["type"])
            or not resolved_use(b, l, q.members[pos], True) or b.site(i) != b.site(a)):
        return
    goal = element(q.shape, pos, q.noun)
    for t in b.overlays[1, q.local]:
        m = t.m
        start = access_name(b, i, m, 0)
        if (not start or not destination(b, t, q) or not on_site(b, i, m) or m.lane
                or m.symbols[0].partition("@")[0] != start):
            continue
        hit = t.match(*arrow_phrase(b, i, start, goal), context=qualifier(b, i))
        cue = agreement(t, hit)
        if cue is None or not check_path(b, j, m, cue):
            continue
        loss = consequence(b, i, start, goal, m.line)
        if (loss and owner(b, q, loss) == cue
                and b.by_target[loss[0]].m.handle == m.endpoints[0]):
            yield route, [hit, loss], m.endpoints[1]


def assigned(b, q, pos, ends):
    for g in ends:
        if g.initializer[:2] != tuple(b.site(q.event)["span"]):
            continue
        group = parts(b, g)
        if (not group or group[0] != [q] or group[1] != pos
                or b.events[g.read]["place"] != dict(local=q.local, projection=[dict(field=pos)])):
            continue
        for t, name in deliveries(b, g):
            proof = staging(b, q, pos, g, ends, t, name, conditional=False)
            if not proof:
                continue
            ids, hits = proof
            if (ids[-1] != q.operands[pos] or not on_site(b, g.final, t.m)
                    or {owner(b, q, hit) for hit in hits} != {""}):
                continue
            yield [*ids, *g.steps], hits, g.initializer


def tuple_stores(b):
    ends = None
    for n in b.kind["Assignment"]:
        if b.rows[n]["rule"] or b.reasons[n] or not (q := complete(b, n)):
            continue
        pieces = [only(arrow(b, q, k)) for k in range(len(q.operands))]
        reason = "temporary tuple filled by explicit field moves"
        if not any(pieces):
            if ends is None:
                ends = [g for a in b.kind["Assignment"] if (g := landing(b, a))]
            pieces = [only(assigned(b, q, k, ends)) for k in range(len(q.operands))]
            reason = "temporary tuple filled for one destructuring assignment"
        if not all(pieces) or len({p[2] for p in pieces}) != 1:
            continue
        ids = [i for seq, _, _ in pieces for i in seq]
        hits = [hit for _, cites, _ in pieces for hit in cites]
        spans = [(t, style, j) for t, *bounds in hits for style, (at, size) in enumerate(bounds)
                 for j in range(at, at + size)]
        if len(set(ids)) == len(ids) and len(set(spans)) == len(spans):
            record(b, [n], hits, reason, ids)
