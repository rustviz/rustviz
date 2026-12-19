"""Mutate the macro expression, expansion, result, owner, field and ordinal."""
from observe_case import Trial, only, replace, summary
from rv3_link_macro_fields import inputs, macro_call, macro_fields, operand


def check(file, o, i, index=None):
    t = Trial(macro_fields, file, o, index if index is not None else i)
    b = t.b
    d = b.d
    w = b.events[i]
    shape = w["aggregate"]
    n = only(j for j in inputs(b, i).values() if operand(b, i, j))
    j, fn, via = operand(b, i, n)
    pos = b.events[n]["ordinal"]
    assert len(t.claim[1]) == 2
    for num, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(num)
        m = d.marks[target]
        for attr, val in [("role", "title"), ("end", 9999), ("symbols", ("wrong_name", "")),
                          ("endpoints", ("wrong_name", None))]:
            t.reject([(d.marks, target, replace(m, **{attr: val}))], attr)
        t.wording(fn, "other!", num)
    t.wording("owns", "borrows", 0)
    t.wording("moved", "copied", 1)
    field = shape["fields"][pos]
    t.wording("with " + field, "with wrong_name", 0)
    k = b.by_target[t.claim[1][0][0]].m
    t.reject([(d.tokens, k.handle, d.tokens[k.handle] - {(k.binding.start, k.binding.stop)})], "definition")
    t.reject([(d.members[k.binding], (pos,), "wrong_name")], "field index")
    t.reject([(d.hir, "initializer", [])], "let")
    t.reject([(d.hir, "argument" if field.isdecimal() else "member_expr", [])], "written slot")
    t.reject([(b.site(j), "macros", [])], "no expansion")
    t.reject([(b.site(j), "callsite", b.site(i)["span"])], "macro span")
    changed = list(shape["fields"])
    changed[pos] = "wrong_name"
    t.change(i, "aggregate", dict(shape, fields=changed))
    t.change(i, "aggregate", dict(shape, constants=[pos]))
    t.change(i, "aggregate", dict(shape, name="Other"))
    t.change(i, "unsize_slice", True)
    t.change(n, "ordinal", 99)
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(j, "callee", "wrong_name")
    t.change(j, "type", "Other")
    t.change(j, "successor", [0, 0])
    if fn == "format!":
        t.change(via[0], "callee", "wrong_name")
        t.change(via[1], "move_out", [])
    return t


check("bkfix3_review", 22, 63)
check("combos/custom_drop_allows_disjoint_borrows_and_two_phase", 9, 9)
check("combos/reborrow_two_phase_disjoint_vec_push", 8, 10)
check("boxed_closure_borrow_1104", 20, 2, 1)
check("boxed_closure_borrow_1104", 20, 2, 3)
check("ctor_not_actor_873", 8, 80)
check("geometry_1907/rv3_1907_1127_29_arrow_along_leg", 6, 45)
check("p4_iterator_storage", 28, 9)
check("rv3_1935_37", 6, 50)
summary()
