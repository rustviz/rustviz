"""Damage each subscript on its own. Distinguish metadata and the value transfer."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_builtin import operands
from rv3_link_subscripts import subscripts
from rv3_transfers import using


def inspect(f, o, index):
    x = Trial(subscripts, f, o, index)
    b = x.b
    ids, cites, reason = x.claim
    for j, (target, *_) in enumerate(cites):
        m = x.d.marks[target]
        x.detach(j)
        for edit in (dict(role="title"), dict(end=m.line + 1)):
            x.reject([(x.d.marks, target, replace(m, **edit))], next(iter(edit)))
        x.wording("indexed element", "first field", j)
    n = only(j for j in ids if b.events[j]["k"] in ("Copy", "Assignment")
             and b.events[j]["place"]["projection"])
    q = b.events[n]
    p = q["place"]
    l = p["local"]
    x.change(n, "type", "wrong")
    x.change(n, "op", "Cast")
    x.reject([(b.v[l], "ty", "wrong")], "wrong aggregate type")
    x.reject([(x.d.hir, "use", [])], "lost definition")
    x.reject([(x.d.hir, "operation", [])], "lost operation")
    x.reject([(x.d.hir, "operation", x.d.hir["operation"] * 2)], "duplicate expression")
    x.reject([(b.site(n), "callsite", [0, 1])], "wrong expansion")
    if q["k"] == "Copy":
        x.change(n, "copy_type", False)
        x.change(n, "move_out", [1])
        x.change(n, "ordinal", 1)
        x.change(ids[1], "constant", True)
        x.change(ids[1], "type", "wrong")
        x.reject([(x.d.hir, "initializer", [])], "missing initializer")
    elif q["constant"]:
        x.change(n, "constant", False)
        x.reject([(x.d.hir, "literal", [])], "removed literal")
    else:
        read, stage, sent, _, _ = ids
        x.change(read, "copy_type", False)
        x.change(read, "place", p)
        x.change(stage, "constant", True)
        x.change(sent, "move_out", [])
        x.change(sent, "ordinal", 1)
        x.reject([(b.site(stage), "span", [0, 1])], "wrong RHS")
    if b.v[l]["ref"]:
        x.reject([(b.v[l], "immutable_ref", not b.v[l]["immutable_ref"])], "wrong reference")
    for pos, step in enumerate(p["projection"]):
        if step == "deref":
            continue
        changed = p["projection"].copy()
        changed[pos] = {"index": 0}
        x.change(n, "place", dict(local=l, projection=changed))
        key = only(b.defs[step["index"]])
        k = b.events[key]
        if k["constant"]:
            x.change(key, "usize", k["usize"] + 1)
        else:
            j = using(b, key)
            x.change(j, "place", dict(local=l, projection=[]))
            x.change(j, "copy_type", False)
            x.change(j, "ordinal", 1)
        x.reject([(b.site(key), "span", [0, 1])], "different index source")
        block = b.blocks[k["at"][0]]
        x.reject([(block, "checked_targets", [])], "missing normal edge")
        args = operands(b, block["end"], "Assert", length=True)
        test = b.definition(args[0])
        cmp = b.events[test]
        x.change(test, "operator", "Ge")
        x.change(args[2], "ordinal", 0)
        x.change(args[0], "move_out", [])
        if cmp["usize"] is not None:
            x.change(test, "usize", cmp["usize"] + 1)
        else:
            x.change(args[1], "ordinal", 0)
            x.change(args[1], "type", "isize")
            meta = b.definition(args[1])
            x.change(meta, "operator", "Not")
            count = operands(b, b.events[meta]["at"], "Operator")[0]
            x.change(count, "type", "wrong")
            if b.events[count]["k"] == "Move":
                ptr = b.definition(count)
                assert ptr not in ids
                x.change(ptr, "input", dict(local=l, projection=[]))
                x.change(ptr, "op", "Ref")
    return x


inspect("aggregate_hold_end_1941", 13, 38).wording("immutable reference", "mutable reference", 1)
inspect("p4_indexed_holders", 6, 49)
inspect("p4_indexed_review", 6, 67).wording("indexed element of the indexed element", "indexed element", 0)
inspect("p4_indexed_review", 17, 99).wording("*slice", "slice", 1)
inspect("index_copy_read", 3, 12).wording("*xs", "xs", 0)
inspect("index_copy_read", 4, 37)
inspect("shapes/cxrt1_f3_index", 3, 21)
inspect("index_assign", 5, 143)
inspect("element_write_in_arm", 3, 67).wording("the _ arm", "the 1 arm")
inspect("ref_cast_borrow_1175", 6, 25)
inspect("rv3_iterator_item_1972", 3, 222).wording("both iterators", "three iterators")
inspect("rv3_iterator_item_1972", 4, 283).wording("stop is true", "stop is false")
inspect("index_assign_through_ref", 3, 53).wording("copy of x", "copy of i", 1)
inspect("index_assign_through_ref", 3, 54).wording("from x", "from i", 0)
summary()
