"""A pair of mutable references exchanged by destructuring assignment.

The two addresses cross through different tuple operands. Each extracted
reference is reborrowed for the store back into the other binding. Check
both transfers before using either caption, including the order in which
it describes the old and new references. The tuple itself is not named.
"""
from dataclasses import dataclass

from rv3_borrows import erased, issue_store, issued, mut_required
from rv3_contact import anchors, on_site, resolved_use
from rv3_link_destructure import packet
from rv3_link_updates import dot
from rv3_observe import LEND, READS, only, quote
from rv3_paths import outcomes
from rv3_transfers import noncopy, using


@dataclass
class Transfer:
    source: int
    dest: int
    steps: tuple
    via: tuple


def single(b, local):
    return only(i for i in b.users[local] if b.events[i]["k"] in LEND | READS)


def crossing(b, q, pos):
    e = b.events
    j = q.operands[pos]
    a = b.definition(j)
    i = using(b, a) if a is not None and e[a]["k"] == "Assignment" else None
    if (i is None or e[i]["place"]["projection"] or e[j]["type"] != e[a]["type"]
            or e[i]["at"] != e[a]["at"] or single(b, e[a]["place"]["local"]) != j or b.site(i)["span"] != q.members[pos]):
        return
    src = e[i]["place"]["local"]
    start = only(n for n in b.defs[src] if b.reaches(n, i))
    last = only(b.peers(e[i]["at"], "ReferenceLastUse", e[i]["place"]))
    if (not b.root(src) or start is None or e[start]["place"] != e[i]["place"]
            or issued(b, start) is None or last is None or e[last]["also_defines"]
            or not resolved_use(b, src, q.members[pos], True)):
        return
    p = dict(local=q.local, projection=[dict(field=pos)])
    k = only(n for n in b.users[q.local] if e[n]["k"] == "Move" and e[n]["place"] == p)
    if k is None or e[k]["fields"] != [str(pos)]:
        return
    h = only(b.peers(e[k]["at"], "Assignment"))
    if h is None or using(b, h) != k or e[h]["place"]["projection"]:
        return
    slot = e[h]["place"]["local"]
    v = b.v[slot]
    if (not v["user"] or v.get("names") or v["arg"] or only(b.defs[slot]) != h
            or not v.get("pattern") or v["source"]["span"] != b.site(h)["span"]):
        return
    u = single(b, slot)
    if (u is None or e[u]["k"] != "Borrow" or e[u]["kind"] != "Mut { kind: Default }"
            or e[u]["place"] != dict(local=slot, projection=["deref"]) or not b.reaches(h, u)):
        return
    r = issue_store(b, u)
    if r is None or issued(b, r) != u or not e[r]["auto_ref"]:
        return
    m = single(b, e[r]["place"]["local"])
    if m is None or b.definition(m) != r or e[m]["type"] != e[r]["type"]:
        return
    z = only(b.peers(e[m]["at"], "Assignment"))
    if z is None or using(b, z) != m or e[z]["place"]["projection"]:
        return
    dst = e[z]["place"]["local"]
    ty = b.v[src]["ty"]
    if (b.v[q.local]["ty"] != f"({ty}, {ty})" or src == dst
            or not b.root(dst) or not resolved_use(b, dst, b.site(h)["span"], True)
            or not all(noncopy(e[n]) for n in (i, j, k, m))
            or any(e[n]["fields"] for n in (i, a, j, h, u, r, m, z))
            or any(e[n]["unsize_slice"] or e[n]["successor"] for n in (a, h, r, z))
            or any(erased(e[n]["type"]) != ty for n in (i, a, j, k, h, r, m, z))
            or any(not b.v[l]["ref"] or b.v[l]["immutable_ref"] or b.v[l]["copy_type"] or b.v[l]["ty"] != ty
                   for l in (src, dst, slot, e[a]["place"]["local"], e[r]["place"]["local"]))):
        return
    if (any(b.site(n) != b.site(i) for n in (a, last)) or b.site(j) != b.site(q.event)
            or any(b.site(n) != b.site(h) for n in (k, u, r, m, z))
            or any(b.site(n)["macros"] or b.site(n)["span"] != b.site(n)["callsite"] for n in (i, h, j))):
        return
    return Transfer(src, dst, (i, a, j, k, h, r), (last, u, m, z))


def exchange(b, q):
    e = b.events
    if (q.shape != dict(kind="tuple", arity=2, constants=[]) or only(b.defs[q.local]) != q.event
            or e[q.event]["successor"] or e[q.event]["unsize_slice"] or outcomes(b, e[q.event]["at"][0])):
        return
    x, y = (crossing(b, q, pos) for pos in range(2))
    if (not x or not y or (x.source, x.dest) != (y.dest, y.source)
            or b.root(x.source) == b.root(x.dest)
            or set(b.users[q.local]) != {x.steps[3], y.steps[3]}):
        return
    # Both reads precede construction. No other access to the two
    # locals or the product can intervene before both stores finish.
    order = [x.steps[0], y.steps[0], q.event, x.steps[4], y.steps[4],
             x.steps[5], x.via[3], y.steps[5], y.via[3]]
    block = e[q.event]["at"][0]
    if (not b.blocks[block]["real"] or b.blocks[block]["cleanup"]
            or any(e[n]["at"][0] != block for n in order)
            or any(e[a]["at"][1] >= e[z]["at"][1] for a, z in zip(order, order[1:]))):
        return
    seen = {q.event, *x.steps, *x.via, *y.steps, *y.via}
    if (len(seen) != 21 or any(b.rows[n]["lane"] != "normal" for n in seen)
            or any(n not in seen and a["place"]["local"] in (x.source, y.source, q.local)
                   and a["at"][0] == block and e[order[0]]["at"] <= a["at"] <= e[order[-1]]["at"]
                   for n, a in enumerate(e))):
        return
    init = only(a for a in b.d.hir["initializer"] if a[4] == b.owner
                and list(a[:2]) == b.site(q.event)["span"] and a[6] == a[10] < a[11] < a[0] < a[1] == a[7])
    if not init:
        return
    bound = init[10]
    for part in (x, y):
        n = part.steps[4]
        pat = b.v[e[n]["place"]["local"]]["pattern"]
        span = tuple(b.site(n)["span"])
        if (pat["span"] != list(init[10:12]) or pat["macros"] or pat["callsite"] != pat["span"]
                or not bound < span[0] < span[1] < init[11]):
            return
        bound = span[1]
        # The compiler's anonymous binding and its use in the store
        # share the span of the written destination.
        op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "assign"
                  and h[:2] == h[6:8] == h[10:12] == span)
        decl = only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[:2] == span)
        use = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == h[5:7] == span)
        if not op or not decl or not use or decl[-1] != use[-1]:
            return
    return x, y


def captions(b, part, other):
    i, z = part.steps[0], other.via[-1]
    dst = b.root(part.dest)
    for t, src in anchors(b, part.source):
        m = t.m
        if (m.lane or src != b.root(part.source) or not dot(b, i, m) or not dot(b, z, m)
                or m.symbols != (src, "") or not mut_required(b, m, b.events[i]["place"])
                or not all(on_site(b, n, m) for n in (*part.steps, *other.steps))):
            continue
        tokens = {(m.binding.start, m.binding.stop), tuple(b.site(i)["span"]), tuple(b.site(z)["span"])}
        if len(tokens) != 3 or not tokens <= b.d.tokens.get(m.handle, set()):
            continue
        full = [f"{src}’s value has moved.", f"You can’t use {src} until this assignment gives it a new value.",
                f"This is the last direct use of the current reference in {src}.",
                f"{src}’s reference moves.", f"{dst} now points to the same value.",
                f"{src} now holds a mutable reference.",
                f"{src} receives a mutable reference to the target of the reference moved from {dst}."]
        brief = [f"{src} moved.", "Unusable until this assignment restores it.",
                 f"Last direct use of the current reference in {src}.", f"Move {src}’s reference for {dst}.",
                 f"{src} gets a mutable reference.",
                 f"Store a mutable reference to the target of the reference moved from {dst} in {src}."]
        if m.words == [" ".join(full), " ".join(brief)]:
            hit = t.match(list(map(quote, full)), list(map(quote, brief)))
            if hit:
                yield hit


def reference_swaps(b):
    if b.body != b.owner:
        return
    for n in b.kind["Assignment"]:
        if (b.events[n].get("aggregate") or {}).get("kind") != "tuple":
            continue
        q = packet(b, n)
        turns = exchange(b, q) if q else None
        if not turns:
            continue
        x, y = turns
        left, right = only(captions(b, x, y)), only(captions(b, y, x))
        indices = (*x.steps, *y.steps)
        if (left and right and left[0] != right[0]
                and all(not b.reasons[i] and not b.rows[i]["rule"] for i in indices)):
            b.record(indices, [left, right], "two mutable references exchanged through distinct fields",
                     via=[n, *x.via, *y.via])
