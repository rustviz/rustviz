"""Cross the closure boundary only for the exact field and receiver."""
from observe_case import Trial, only, replace, summary
from rv3_link_capture_methods import capture_methods, construction, resolve


def check(f, body, event, i):
    x = Trial(capture_methods, f, body, event)
    b = x.b
    a, ctor, ops = built = construction(b)
    field, member, c, ids, _ = resolve(b, i, built)
    key = field.binding
    n = field.operand
    assert all(b.events[j]["k"] not in ("Borrow", "LoanEnd") for j in x.claim[0])
    x.detach(0)
    x.wording("Inside the closure", "Before the closure")
    k = x.claim[1][0][0]
    m = x.d.marks[k]
    x.wording("captured " + m.column, "captured something", 0)
    x.wording(c.function, "other_fn", 0)
    x.reject([(x.d.marks, k, replace(m, role="arrow"))], "role")
    x.reject([(x.d.marks, k, replace(m, endpoints=("other", None)))], "endpoint")
    if m.lane:
        x.reject([(x.d.marks, k, replace(m, lane=""))], "removed creation lane")
    handle = only(h for h, bind in x.d.chosen.items() if key == bind and x.d.columns[h] == key.name)
    for h, span in ((m.handle, tuple(b.site(i)["span"])), (handle, (key.start, key.stop))):
        x.reject([(x.d.tokens, h, x.d.tokens[h] - {span})], "column token")
    for h in ("use", "application", "argument", "closure"):
        x.reject([(x.d.hir, h, [])], "missing " + h)
        x.reject([(x.d.hir, h, x.d.hir[h] * 2)], "duplicate " + h)
    debug = only(z for z in b.v[1]["names"] if z["place"] == field.place)
    x.reject([(debug, "name", "other")], "debug name")
    x.reject([(debug["place"], "projection", [dict(field=91)])], "debug projection")
    x.reject([(b.v[1], "ty", "&Other")], "closure receiver")
    x.change(i, "place", dict(local=1, projection=[dict(field=99)]))
    x.change(i, "fields", ["other"])
    x.change(c.result, "callee", "other::method")
    x.change(c.result, "successor", [0, 0])
    moved = c.args[1]
    x.change(moved, "ordinal", 2)
    x.change(moved, "type", "Other")
    x.change(moved, "move_out", [])
    if b.events[i]["k"] == "Reservation":
        x.reject([(b.raw["loans"][b.events[i]["loan"]], "activate", None)], "lost activation")

    def raw(j):
        return only(r for r in a.raw["events"] if r == a.events[j])

    agg = raw(ctor)["aggregate"]
    x.reject([(agg, "owner", 9999)], "another closure")
    x.reject([(agg, "arity", agg["arity"] + 1)], "another arity")
    x.reject([(raw(n), "type", "Other")], "capture type")
    x.reject([(raw(n), "ordinal", 88)], "capture slot")
    if member:
        x.reject([(x.d.hir, "field", [])], "written field")
        base = raw(n)
        if field.by_ref:
            w = a.definition(n)
            base = raw(only(a.peers(a.events[w]["at"], "Borrow")))
            x.reject([(raw(w), "op", "Use")], "missing outer loan")
        x.reject([(base, "fields", ["other"])], "another member")
        x.reject([(base, "place", dict(local=key.local, projection=[dict(field=91)]))], "other projection")
    return x


arms = "closure_capture_arm_tail_1523"
check(arms, 4, 3, 2)
check(arms, 6, 4, 1)
check("closure_in_one_line_arm_1420", 10, 4, 1)
check("closure_in_one_line_arm_1420", 10, 11, 8)
check("closure_disjoint_field_capture", 7, 4, 1)
check("closure_tuple_element_capture", 4, 7, 1)
check("combos/ed2024_two_closures_mut_borrow_disjoint_fields", 7, 0, 2)
check("rv3_issues/1758_closure_two_field_captures", 7, 6, 3)
check("rv3_part_loan_titles", 22, 13, 13)
summary()
