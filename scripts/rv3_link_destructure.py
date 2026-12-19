"""Assignments lowered to a pattern followed by individual stores.

The left side is an HIR initializer pattern of fresh hidden bindings.
Even for (a,b)=(b,a) the value is not moved directly between a and b.
Follow the field into the binding, out to a scratch slot, then into
the written place. On a join every incoming value needs its own proof.
"""
from dataclasses import dataclass

from rv3_borrows import erased, mut_required
from rv3_contact import access_name, anchors, on_site, qualifier, resolved_use
from rv3_destruction import ord_name
from rv3_inventory import loc
from rv3_link_patterns import constructor, path_to
from rv3_literals import Product, staged, written
from rv3_observe import LEND, READS, only, quote
from rv3_receipts import inputs
from rv3_transfers import consequence, noncopy, using
from rv3_unpack import from_call


@dataclass
class Landing:
    read: int
    steps: tuple
    initializer: tuple
    final: int


def relay(b, n, span, ty):
    """Both private slots have a single definition and a single use."""
    slot = b.events[n]["place"]
    l = slot["local"]
    if (slot["projection"] or only(b.defs[l]) != n or erased(ty) != b.v[l]["ty"]
            or b.events[n]["type"] != ty or b.v[l]["source"]["span"] != span):
        return
    i = only(j for j in b.users[l] if b.events[j]["k"] in READS | LEND)
    if i is None:
        return
    e = b.events[i]
    a = only(b.peers(e["at"], "Assignment"))
    if (a is None or using(b, a) != i or not noncopy(e) or e["place"] != slot
            or e["type"] != ty or b.events[a]["type"] != ty or not b.reaches(n, i)
            or b.site(a)["span"] != span or b.site(a)["callsite"] != span
            or b.site(a)["macros"] or not path_to(b, n, a)):
        return
    return i, a


def landing(b, a):
    e = b.events[a]
    l = e["place"]["local"]
    v = b.v[l]
    pat = v.get("pattern")
    if (not v["user"] or v.get("names") or not pat or v["arg"] or v["copy_type"]
            or e.get("op") != "Use" or b.site(a)["macros"]):
        return
    i = using(b, a)
    if i is None or not noncopy(b.events[i]) or b.events[i]["type"] != e["type"]:
        return
    span = b.site(a)["span"]
    if (b.site(a)["callsite"] != span or pat["macros"] or pat["span"] != pat["callsite"]
            or not pat["span"][0] <= span[0] < span[1] <= pat["span"][1]):
        return
    pair = relay(b, a, span, e["type"])
    if not pair or not b.scratch(b.events[pair[1]]["place"]["local"]):
        return
    end = relay(b, pair[1], span, e["type"])
    if not end:
        return
    final = end[1]
    dst = b.events[final]["place"]
    if (not b.root(dst["local"]) or not resolved_use(b, dst["local"], span, not dst["projection"])
            or not dst["projection"] and b.v[dst["local"]]["ty"] != erased(e["type"])):
        return
    # The compiler's binding and the assignment to the original place
    # share this exact span. Require *both* HIR uses and the operation.
    x = tuple(span)
    h = b.d.hir
    op = only(r for r in h["operation"] if r[4] == b.owner and r[-1] == "assign"
              and r[:2] == r[6:8] == r[10:12] == x)
    definition = only(r for r in h["definition"] if r[4] == b.owner and r[:2] == x)
    arg = only(r for r in h["use"] if r[4] == b.owner and r[:2] == r[5:7] == x)
    init = only(r for r in h["initializer"] if r[4] == b.owner and list(r[10:12]) == pat["span"]
                and r[6] <= r[10] < r[11] < r[0] < r[1] <= r[7])
    if op and definition and arg and init and definition[-1] == arg[-1]:
        return Landing(i, (i, a, *pair, *end), init, final)


def deliveries(b, goal):
    p = b.events[goal.final]["place"]
    for t in b.participants[p["local"]]:
        m = t.m
        if (m.role == "dot" and m.line == m.end and m.endpoints == (m.handle, None)
                and on_site(b, goal.final, m) and (name := access_name(b, goal.final, m))
                and name == m.column):
            yield t, name


def alternatives(b, l, j, starts, *, sibling=None):
    """All predecessors of a read must pass a distinct defining cut.

    No cycles, partial clobbers or alternate edges from a call. Requiring
    normal completion from each definition also excludes early exits
    after staging a value that would not reach the advertised store.
    """
    if not starts or not all(path_to(b, i, j) for i in starts):
        return False
    sites = {tuple(b.events[i]["at"]): i for i in starts}
    if len(sites) != len(starts):
        return False
    arrived = set()
    seen = set()
    todo = [tuple(b.events[j]["at"])]
    while todo:
        k, pos = pt = todo.pop()
        if pt in seen:
            continue
        seen.add(pt)
        pred = [(k, pos - 1)] if pos else b.pred.get(pt, ())
        if not pred or pt == (0, 0) or not b.blocks[k]["real"] or b.blocks[k]["cleanup"]:
            return False
        for before in pred:
            if before in sites:
                i = sites[before]
                edge = b.events[i].get("successor")
                if edge and edge != list(pt):
                    return False
                arrived.add(i)
                continue
            for n in b.at.get(loc(before), ()):
                if b.events[n]["place"]["local"] == l and not (sibling and sibling(n)):
                    return False
            todo.append(before)
    return arrived == set(starts)


def packet(b, n):
    """A tuple arm among several definitions of one hidden result."""
    e = b.events[n]
    l = e["place"]["local"]
    shape = e.get("aggregate")
    if (not shape or shape["kind"] != "tuple" or e["place"]["projection"] or not b.scratch(l)
            or b.site(n)["macros"] or b.v[l]["ty"] != erased(e["type"])):
        return
    expr = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and list(h[:2]) == b.site(n)["span"])
    ops = inputs(b, n)
    if not expr or not ops or expr[6:] != ("tuple", shape["arity"]):
        return
    fields = [h for h in b.d.hir["member_expr"] if h[4:6] == expr[4:6]]
    members = {h[6]: list(h[:2]) for h in fields if expr[0] < h[0] < h[1] < expr[1]}
    if len(fields) == shape["arity"] and set(members) == set(range(len(fields))):
        return Product(n, l, shape, ops, members, "a temporary tuple")


def parts(b, goal):
    read = b.events[goal.read]
    p = read["place"]
    l = p["local"]
    if (not b.scratch(l) or len(p["projection"]) != 1
            or not isinstance(p["projection"][0], dict) or "field" not in p["projection"][0]):
        return
    pos = p["projection"][0]["field"]
    items = []
    for n in b.defs[l]:
        q = written(b, n) or constructor(b, n) or packet(b, n)
        x, y = b.site(n)["span"]
        if (not q or q.shape["kind"] not in ("tuple", "struct") or pos not in q.operands
                or not goal.initializer[0] <= x < y <= goal.initializer[1]
                or b.site(n)["callsite"] != [x, y] or not noncopy(b.events[q.operands[pos]])
                or read["fields"] != [q.shape["fields"][pos] if q.shape["kind"] == "struct" else str(pos)]
                or b.events[q.operands[pos]]["type"] != read["type"]):
            return
        items.append(q)

    def sibling(i):
        e = b.events[i]
        proj = e["place"]["projection"]
        if not noncopy(e) or len(proj) != 1 or not isinstance(proj[0], dict):
            return False
        other = proj[0].get("field")
        return (other is not None and other != pos and proj == [dict(field=other)]
                and all(other in q.operands and b.events[q.operands[other]]["type"] == e["type"] for q in items))

    if items and alternatives(b, l, goal.read, b.defs[l], sibling=sibling):
        return items, pos


def writes(b, goal, ends, p):
    return [g for g in ends if g.initializer == goal.initializer and b.events[g.final]["place"] == p]


def ordered(b, goal, ends, t, hit):
    """If a place occurs twice, verify its position in both styles."""
    group = writes(b, goal, ends, b.events[goal.final]["place"])
    if len(group) == 1:
        return not any(h.endswith(" reassignment, ") for seq in t.words for h, _ in seq)
    group.sort(key=lambda x: b.site(x.final)["span"])
    if not all(path_to(b, x.final, y.final) for x, y in zip(group, group[1:])):
        return False
    expected = [f"After the {ord_name(k)} reassignment, " for k in range(len(group))]
    for seq, (index, _) in zip(t.words, hit[1:], strict=True):
        heads = [(i, h) for i, (h, _) in enumerate(seq) if h.endswith(" reassignment, ") and h.startswith("After")]
        if [h for _, h in heads] != expected or sum(i <= index for i, _ in heads) != group.index(goal) + 1:
            return False
    return True


def same_path(b, hits, conditional):
    paths = []
    for target, x, y in hits:
        t = b.by_target[target]
        left, right = (seq[i][0] for seq, (i, _) in zip(t.words, (x, y), strict=True))
        if left != right or left == "On this path, " and not t.m.lane:
            return False
        paths.append(left)
    if not conditional:
        return True
    # The destination is shared. Require a condition on its receipt
    # and on the loss. A following staging sentence can continue it.
    if not paths[0] or paths[0] != paths[2]:
        return False
    if paths[1]:
        return paths[1] == paths[0]
    return all(sum(a) == z[0] for a, z in zip(hits[0][1:], hits[1][1:], strict=True))


def staging(b, q, pos, goal, ends, t, name, *, conditional):
    route = staged(b, q, pos)
    if not route:
        if not conditional and on_site(b, q.event, t.m):
            proof = only(from_call(b, q, pos, t, name))
            if (proof and path_to(b, proof[0][0], q.event) and same_path(b, proof[1], False)
                    and ordered(b, goal, ends, t, proof[1][-1])):
                return proof
        return
    return routed(b, q, goal, ends, t, name, route, q.members[pos], conditional=conditional)


def routed(b, q, goal, ends, t, name, route, operand, *, conditional, closing=None, inner=False):
    """A named operand, its intermediate store and the actual Aggregate input."""
    i, a, m = route
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    if (not noncopy(e) or p["projection"] or not b.root(l) or b.v[l]["copy_type"]
            or erased(e["type"]) != b.v[l]["ty"] or not path_to(b, a, q.event)
            or b.v[b.events[m]["place"]["local"]]["ty"] != b.v[l]["ty"]
            or not resolved_use(b, l, operand, True)):
        return
    restored = writes(b, goal, ends, p)
    if restored and not all(path_to(b, i, g.final) for g in restored):
        return
    for start, src in anchors(b, l):
        mark = start.m
        if (not on_site(b, i, mark) or not inner and not on_site(b, m, mark) or mark.end != mark.line
                or mark.endpoints != (mark.handle, None)):
            continue
        if restored:
            if not mut_required(b, mark, p):
                continue
            term = "(?:resource|value)" if e["repr"]["glue"] else "value"
            lost = start.match([quote(f"{src}’s ") + term + quote(" has moved."),
                                quote(f"You can’t use {src} until this assignment gives it a new value.")],
                               [quote(f"{src} moved."), quote("Unusable until this assignment restores it.")],
                               context=qualifier(b, i))
        else:
            lost = consequence(b, i, src, name, mark.line)
        if not lost or lost[0] != start.target:
            continue
        if closing:
            forms = (quote(f"{name} receives the value moved from {src} once the let ends on L{closing}."),
                     quote(f"{name} gets the value moved from {src} at binding (L{closing})."))
        else:
            forms = (quote(f"{name} receives the value moved from {src}."),
                     "[Ss]" + quote(f"tore the value moved from {src} in {name}."))
        joined = t.match(*forms, context=qualifier(b, i, distinguish=conditional))
        intro = start.match(["[Tt]" + quote(f"his moves {src} into a temporary."),
                             quote(f"The assignment to {name} uses that value.")],
                            quote(f"{src} moves into a temporary for {name}."), context=qualifier(b, i))
        if (joined and intro and ordered(b, goal, ends, t, joined)
                and same_path(b, [lost, intro, joined], conditional)):
            return list(route), [lost, intro, joined]


def destructure(b):
    ends = [part for a in b.kind["Assignment"] if (part := landing(b, a))]
    for goal in ends:
        group = parts(b, goal)
        if not group:
            continue
        items, pos = group
        for t, name in deliveries(b, goal):
            proofs = [staging(b, q, pos, goal, ends, t, name, conditional=len(items) > 1) for q in items]
            if not all(proofs):
                continue
            events = [j for seq, _ in proofs for j in seq]
            citations = [hit for _, hits in proofs for hit in hits]
            if len(set(events)) != len(events) or len({hits[0][0] for _, hits in proofs}) != len(items):
                continue
            if len(items) > 1 and len({t.words[0][hits[-1][1][0]][0] for _, hits in proofs}) != len(items):
                continue
            if len(items) > 1:
                reason = "all incoming moves reach one destructuring assignment"
            elif b.events[events[0]]["k"] == "CallResult":
                reason = "call result through a hidden pattern binding"
            else:
                reason = "temporary field routed through destructuring assignment"
            b.record([*events, *goal.steps], citations, reason, via=[q.event for q in items])
            break
