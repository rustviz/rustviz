"""Perturb the method, environment, projected binding and return separately."""
import sys

from observe_case import Body, Trial, base, counts, only, pointer_targets, rb, replace, summary
from rv3_borrows import loan_key
from rv3_link_capture_methods import construction
from rv3_link_o_capturecalls import loan, run


def check(program, owner, n, reason):
    x = Trial(run, program, owner, n, expect=reason)
    b, d = x.b, x.d
    i = only(h for h in b.kind["Borrow"] + b.kind["Reservation"]
             if loan_key(b.events[h]) == loan_key(b.events[n]))
    q = b.events[i]
    f, member, c, ids, _ = loan(b, i, construction(b))
    a, key = f.parent, f.binding
    end = only(h for h in ids if b.events[h]["k"] == "LoanEnd")
    e = b.events[end]
    stage = only(h for h in ids if b.events[h]["k"] == "Assignment")
    keys, hits, _ = x.claim
    assert set(keys) <= {i, end} and (reason != activated or keys == (end,))
    assert len(hits) == (3 if reason == nested else 1)
    num = only({h[0] for h in hits})
    m = d.marks[num]
    x.detach(0)
    x.wording("Inside the closure", "Outside the closure", 0)
    x.wording("captured " + m.column, "captured other", 0)
    x.wording(c.function, "other_method", 0)
    if reason == activated:
        x.wording("until", "after", 0)
        x.reject([(b.raw["loans"][q["loan"]], "activate", None)], "no activation")
    else:
        x.wording("ends", "starts", 0)
        x.wording("immutable", "mutable", 0)
    if reason == nested:
        x.wording("get", "other", 1)
        j = only(h for h in b.kind["Borrow"] if h != i and b.events[h]["place"] == q["place"])
        child = loan(b, j, construction(b))[2]
        x.change(child.result, "callee", "other")
        x.change(j, "fields", ["other"])
        x.change(child.result, "successor", [0, 0])
        x.reject([(b.raw["inferred"], str(b.events[j]["region"]), "")], "missing inner region")
    for prop, val in (("role", "arrow"), ("endpoints", m.endpoints[::-1]), ("end", 9999)):
        x.reject([(d.marks, num, replace(m, **{prop: val}))], prop)
    if m.lane:
        x.reject([(d.marks, num, replace(m, lane=""))], "missing capture lane")
    x.reject([(d.declared, m.handle, [])], "axis declaration")
    root = only(h for h, k in d.chosen.items() if k == key and d.columns[h] == key.name)
    for h, span in ((m.handle, tuple(b.site(i)["span"])), (root, (key.start, key.stop))):
        x.reject([(d.tokens, h, d.tokens[h] - {span})], "linked token")
    for k in ("definition", "binding", "use", "closure", "application", "argument"):
        x.reject([(d.hir, k, [])], k)
        x.reject([(d.hir, k, d.hir[k] * 2)], "ambiguous " + k)
    x.reject([(d.by_definition, (a.body, key.start, key.stop), None)], "other declaration")
    debug = only(r for r in b.v[1]["names"] if r["place"] == f.place)
    x.reject([(debug, "name", "other")], "debug name")
    x.reject([(debug["source"], "span", [0, 1])], "debug location")
    x.reject([(debug["place"], "projection", [dict(field=91)])], "debug field")
    x.reject([(b.v[1], "ty", "&Other")], "environment type")
    x.reject([(b.v[1], "arg", False)], "environment input")

    def raw(j):
        return only(r for r in a.raw["events"] if r == a.events[j])

    agg = raw(f.creation)["aggregate"]
    x.reject([(agg, "owner", 99999)], "different constructor")
    x.reject([(agg, "arity", agg["arity"] + 1)], "other environment size")
    x.reject([(raw(f.operand), "ordinal", 87)], "capture ordinal")
    x.reject([(raw(f.operand), "type", "u8")], "capture type")
    src = raw(f.operand)
    if f.by_ref:
        w = a.definition(f.operand)
        x.reject([(raw(w), "op", "Use")], "constructor borrow")
        src = raw(only(a.peers(a.events[w]["at"], "Borrow")))
    x.reject([(src, "place", dict(local=0, projection=[]))], "capture place")
    if member:
        x.reject([(d.hir, "field", [])], "field")
        x.reject([(d.hir, "field", d.hir["field"] * 2)], "ambiguous field")
        x.reject([(src, "fields", ["other"])], "other field name")
        x.reject([(src, "place", dict(local=key.local, projection=[dict(field=91)]))], "other field index")
    x.reject([(b.blocks[q["at"][0]], "real", False)], "unreachable issue")
    x.reject([(b.site(i), "macros", ["m!"])], "issue origin")
    x.reject([(c.site, "macros", ["m!"])], "method origin")
    x.change(i, "place", dict(local=1, projection=[dict(field=98)]))
    x.change(i, "fields", ["other"])
    x.change(i, "store", dict(local=1, projection=[]))
    x.change(stage, "type", "&Other")
    x.change(stage, "op", "Use")
    x.change(c.args[1], "ordinal", 0)
    x.change(c.args[1], "move_out", [])
    x.change(c.result, "successor", [0, 0])
    x.change(c.result, "callee", "other")
    def absent(container, prop, value, label):
        # Inferred endpoints are generated in inventory order. Removing
        # one can shift another loan into the old row. Check every event
        # of this loan, keyed by issue and region, in the rebuilt body.
        assert container[prop] != value
        old, container[prop] = container[prop], value
        try:
            new = x.read()
            same = [h for h in new.kind[q["k"]] + new.kind["LoanEnd"]
                    if loan_key(new.events[h]) == loan_key(q)]
            assert any(new.events[h]["k"] == q["k"] for h in same)
            assert all(not new.reasons[h] for h in same), (program, owner, n, label, same)
            counts[label] += 1
        finally:
            container[prop] = old

    k = str(q["region"])
    if q["loan"] is None:
        # For reconstructed endpoints mutate the input region and edges.
        table = b.raw["inferred"]
        absent(table, k, "", "missing inferred region")
        u = e["successor"]
        for prop in ("targets", "checked_targets"):
            absent(c.block, prop, [p for p in c.block[prop] if p != u], prop)
    else:
        table = b.raw["indexed"]
        x.change(end, "imaginary", True)
        x.change(end, "place", q["store"])
        x.change(end, "successor", [0, 0])
        x.change(i, "region", 99999)
        x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "wrong index")
        x.reject([(table, k, "")], "missing indexed region")
    bb, ix = e["successor"]
    absent(table, k, table[k] + f" bb{bb}[{ix}]", "live past return")


variable = "method loan on a captured variable"
field = "method loan on a captured field"
activated = "activated method on a captured receiver ends"
nested = "captured receiver around a nested method"
check("closure_capture_arm_tail_1523", 6, 1, variable)
check("closure_in_arm_nested_if_1528", 4, 2, variable)
check("closure_in_one_line_arm_1420", 10, 9, variable)
check("closure_arg_move_captures", 12, 5, field)
check("closure_tuple_element_capture", 4, 1, field)
check("rv3_issues/1758_closure_two_field_captures", 7, 3, field)
check("closure_capture_arm_tail_1523", 4, 7, activated)
check("combos/ed2024_two_closures_mut_borrow_disjoint_fields", 7, 7, activated)
check("rv3_part_loan_titles", 22, 18, activated)
check("edition2024/rv3_1954_short_circuit", 4, 1, nested)
check("rv3_1954_inline_calls", 23, 4, nested)

folder = base / sys.argv[1]
for name, owner, n in (("combos/closure_returning_option_uses_try_op_independently", 4, 42),
                       ("combos/closure_captures_ref_field_by_copy_not_whole_struct", 8, 1),
                       ("alias_d_capture", 9, 1), ("closure_value_not_resource", 11, 8)):
    d = rb.Drawing(folder, folder / (name + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[n]
summary()
