"""Rebuild the joint proof after changing one compiler or panel premise."""
from observe_case import Trial, only, replace, summary
from rv3_scope_exits import both, repeated_exits


def pair(file, body, index):
    a = Trial(repeated_exits, file, body, index)
    ids, terms, _ = a.claim
    ends = ids[:2]
    split = both(a.b, ends)
    target = terms[0][0]
    m = a.d.marks[target]
    a.detach(0)
    for field, value in [("endpoints", ("wrong", None)), ("role", "call"), ("end", 8192)]:
        a.reject([(a.d.marks, target, replace(m, **{field: value}))], field)
    key = m.binding
    a.reject([(a.d.tokens, m.handle, a.d.tokens[m.handle] - {(key.start, key.stop)})], "definition token")
    a.wording("on both paths", "on one path", 0)
    a.wording("goes out of scope", "holds a value", 0)
    a.wording(key.name + " goes", "other goes", 0)
    switch = a.b.blocks[split]
    x, y = switch["targets"]
    a.reject([(switch, "targets", [x, y, [0, 0]])], "uncovered alternative")
    a.reject([(switch, "targets", [x, x])], "same alternative")
    a.reject([(switch, "switch", [])], "not a switch")
    a.reject([(switch, "tested", None)], "unconfirmed discriminant")
    for n in ends:
        a.reject([(a.b.site(n), "ends_slot", 0)], "other slot")
        a.reject([(a.b.site(n), "span", [0, 1])], "other closing position")
        a.change(n, "place", dict(local=0, projection=[]))
    if len(ids) == 2:
        a.wording("paths.", "paths. Resource dropped.", 0)
        return a
    assert len(ids) == 6
    a.wording("dropped.", "retained.", 0)
    for i, j in zip(ids[2::2], ids[3::2], strict=True):
        a.change(i, "tracked", False)
        a.change(i, "initialized", [])
        a.change(i, "normal", [0, 0])
        a.change(i, "replace", True)
        e = only(x for x in a.raw["runtime"] if dict(x, k="RuntimeDrop") == a.b.events[j])
        a.reject([(e, "glue", False)], "no destructor")
        a.reject([(e, "guard", {"flag": 42})], "conditional destruction")
        a.reject([(e, "place", dict(local=0, projection=[]))], "other occupant")
    return a


a = pair("combos/or_pat_inside_let_chain", 3, 38)
a.reject([(a.b.blocks[8], "targets", [[8, 0]])], "cycle on success")
a.reject([(a.b.blocks[8], "targets", [[9, 0], [19, 0]])], "path skips exit")
pair("combos/let_chain_with_nested_match_in_condition", 3, 25)
pair("edition2024/closure_keeps_param_borrow_1419", 3, 94)
pair("edition2024/let_chain_join_before_if_1460", 5, 70)
pair("edition2024/rv3_1955_13", 6, 98)
pair("match_guard_temporary_1167", 5, 54)
pair("p4_note_review", 7, 35)
summary()
