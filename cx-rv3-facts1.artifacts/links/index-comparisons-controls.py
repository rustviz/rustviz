"""Distinguish the assertion input from the indexed result and its use."""
from observe_case import Trial, replace, summary
from rv3_link_index_comparisons import index_comparisons, operand, subscript


def trial(f, owner, key, result, label, pos, *, field=False, through=False):
    t = Trial(index_comparisons, f, owner, key)
    b = t.b
    q = subscript(b, result)
    direction, mode, via = operand(b, q)
    assert direction == pos
    loan, stage, moved = q.inputs()
    source, pack, a, z, compare = via
    ix = t.claim[1][0][0]
    m = t.d.marks[ix]
    t.detach(0)
    t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
    t.reject([(t.d.marks, ix, replace(m, symbols=("other", "")))], "symbols")
    t.reject([(t.d.marks, ix, replace(m, lane="999.0"))], "lane")
    t.reject([(t.d.tokens, m.handle, set())], "absent subscript token")
    t.wording("for " + label, "for other[7]")
    t.wording("borrow", "copy")
    if key == result:
        t.wording(pos + " side", "other side")
        t.wording("assert_eq!", "assert_ne!")
        t.wording("reborrow", "copy")
        assert len(t.claim[1]) == 2
    checks = ["use", "operation", "literal", "leg"]
    if field or through:
        checks.append("field")
    for h in checks:
        t.reject([(t.d.hir, h, [])], "absent " + h)
        t.reject([(t.d.hir, h, t.d.hir[h] * 2)], "ambiguous " + h)
    t.change(loan, "kind", "Mut { kind: Default }")
    t.change(loan, "store", dict(local=0, projection=[]))
    t.change(loan, "place", dict(local=0, projection=[]))
    t.change(stage, "auto_ref", False)
    t.change(stage, "type", "&mut Other")
    t.change(stage, "op", "Use")
    t.change(result, "callee", "std::ops::IndexMut::index_mut")
    t.change(result, "arity", 1)
    t.change(result, "type", "&Other")
    t.change(result, "place", dict(local=0, projection=[]))
    t.change(pack, "aggregate", dict(b.events[pack]["aggregate"], arity=3))
    for i in (moved, a, z):
        t.change(i, "move_out", [])
        t.change(i, "copy_type", False)
        t.change(i, "ordinal", 7)
        t.change(i, "place", dict(local=0, projection=[]))
        t.change(i, "op", "Use")
    t.change(moved, "type", "&Other")
    t.change(source, "kind", "Mut { kind: Default }")
    t.change(source, "place", dict(b.events[source]["place"], projection=["deref", dict(field=3)]))
    t.change(source, "store", dict(local=0, projection=[]))
    t.change(compare, "type", "i32")
    if mode == "copy":
        t.change(compare, "operator", "Ne")
    else:
        t.change(compare, "callee", "std::cmp::PartialEq::ne")
    if through:
        t.change(source, "fields", ["1"])
    if field:
        t.change(loan, "fields", ["1"])


projection = "known_bugs/projected_receiver_loans_1898"
values = "vec_element_evaluation_1682"
trial(projection, 3, 29, 30, "v[0]", "left")
trial(projection, 3, 119, 118, "refs[0]", "left")
trial(projection, 6, 109, 110, "out[0]", "left", through=True)
trial(projection, 7, 44, 43, "out[0]", "left", through=True)
trial("p4_iterator_storage", 28, 61, 61, "wrapped.0[0]", "left", field=True)
trial("holder_occupancy_q_occ", 5, 61, 60, "refs[0]", "left")
trial(values, 3, 30, 29, "values[0]", "left")
trial(values, 3, 178, 177, "counts[0]", "right")
trial(values, 3, 177, 177, "counts[0]", "right")
summary()
