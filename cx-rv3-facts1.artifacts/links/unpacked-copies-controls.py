"""The hidden slots, the landing and each path to the copied field."""
from observe_case import Trial, only, replace, summary
from rv3_link_unpacked_copies import landing, unpacked_copies, writers


def trial(f, owner, key, first, *, split=False, crossing=False, field=False):
    t = Trial(unpacked_copies, f, owner, key)
    b = t.b
    route = landing(b, first)
    g, pos, _ = route
    origins, steps, roots = writers(b, *route)
    assert set(g.steps) <= set(t.claim[0])
    assert split == (len(origins) > 1)
    for fact in ("operation", "initializer", "definition", "binding", "use"):
        t.reject([(t.d.hir, fact, [])], "missing " + fact)
        t.reject([(t.d.hir, fact, t.d.hir[fact] * 2)], "duplicate " + fact)
    for j, (ix, *_) in enumerate(t.claim[1]):
        if ix in {h[0] for h in t.claim[1][:j]}:
            continue
        t.detach(j)
        m = t.d.marks[ix]
        t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
        t.reject([(t.d.marks, ix, replace(m, symbols=("unrelated", "")))], "symbols")
        key = m.binding
        root = only(h for h, title in b.d.columns.items()
                    if title == m.column.partition(".")[0] and b.binding(m, h) == key)
        t.reject([(t.d.tokens, root, t.d.tokens[root] - {(key.start, key.stop)})], "root token")
    if field:
        t.wording("w.1", "w.0", 0)
        t.wording("w.1", "w.0", 2)
    if split:
        t.wording("c is true", "c is false", 0)
        t.wording("else branch", "then branch", 3)
        t.wording("else branch", "then branch", 5)
        t.reject([(t.d.hir, "leg", [])], "missing legs")
    if crossing:
        block = b.blocks[b.events[steps[0]]["at"][0]]
        t.reject([(block, "targets", [*block["targets"], [0, 0]])], "alternate path")
        edge = b.blocks[block["targets"][0][0]]
        t.reject([(edge, "checked_targets", [])], "unverified path")
    if roots:
        i = roots[0]
        t.change(i, "aggregate", dict(b.events[i]["aggregate"], constants=[pos]))
        t.change(i, "type", "Other")
        for fact in ("member_expr", "product_expr"):
            t.reject([(t.d.hir, fact, [])], "missing " + fact)
            t.reject([(t.d.hir, fact, t.d.hir[fact] * 2)], "duplicate " + fact)
    t.wording("temporary", "different place", 0)
    t.wording("a copy of", "the other value of", 2)
    t.change(g.read, "fields", ["other"])
    t.change(g.read, "place", dict(b.events[g.read]["place"], projection=[dict(field=1-pos)]))
    for i in set(g.steps) | set(steps) | {n for n, _ in origins}:
        q = b.events[i]
        t.change(i, "type", "Other")
        t.change(i, "op", "Cast")
        t.change(i, "repr", dict(q["repr"], glue=True))
        if i != g.read:
            t.change(i, "place", dict(q["place"], projection=["deref"]))
        if q["k"] in ("Move", "Copy"):
            t.change(i, "copy_type", False)
            t.change(i, "move_out", [] if q["k"] == "Move" else [1])
            t.change(i, "ordinal", 9)


trial("tuple_destructure_assign", 4, 9, 9)
trial("tuple_destructure_assign", 4, 12, 11)
trial("tuple_destructure_assign", 4, 16, 9)
trial("destructure_assign_parts_1412", 17, 69, 69, field=True)
trial("destructure_assign_parts_1412", 17, 81, 69, field=True)
trial("p4_join_review", 6, 16, 16, crossing=True)
trial("p4_join_review", 6, 9, 18, split=True)
trial("p4_join_review", 6, 27, 18, split=True)
summary()
