"""Check the order, types, loan identity and actual vector allocation."""
from observe_case import Trial, summary
from rv3_link_elements import vector_inputs
from rv3_calls import call
from rv3_transfers import using


def trial(file, body, n):
    a = Trial(vector_inputs, file, body, n)
    b = a.b
    j, stage, *_ = b.placements[b.reasons[n][0]]["via"]
    c = call(b, j)
    q = b.events[stage]
    p = q["place"]
    value = b.events[n]
    writer = b.definition(n)
    assert writer is not None
    for index in range(len(a.claim[1])):
        a.detach(index)
    a.change(n, "move_out", [])
    a.change(n, "copy_type", not value["copy_type"])
    a.change(n, "ordinal", 999)
    a.change(n, "place", dict(local=0, projection=[]))
    a.change(j, "callee", "other")
    a.change(j, "arity", 0)
    a.change(j, "type", "String")
    a.change(j, "place", dict(local=0, projection=[]))
    a.change(stage, "place", dict(p, projection=["deref", dict(field=0), dict(field=0), dict(field=0)]))
    a.change(stage, "aggregate", dict(q["aggregate"], arity=99))
    a.change(writer, "type", "i128")
    sent = c.args[1]
    a.change(sent, "move_out", [])
    step = b.definition(sent)
    a.change(step, "op", "Cast")
    a.change(using(b, step), "move_out", [])
    a.reject([(b.d.hir, "product_expr", [])], "no HIR array")
    a.reject([(b.d.hir, "member_expr", [])], "no HIR element")
    return a


x = trial("approx_element_ref_689", 3, 7)
x.wording("element 0", "element 1", 0)
x.wording("slots[0]", "slots[1]", 1)
x.wording("mutable reference", "immutable reference", 1)
x.change(2, "kind", "Shared")
x.change(4, "region", x.b.events[2]["region"])
x.change(4, "place", dict(local=1, projection=[]))
x.change(1, "callee", "wrong")
x = trial("array_of_mut_refs_1330", 6, 16)
x.wording("moved from a", "moved from b", 0)
x.wording("k[0]", "k[1]", 2)
x.change(11, "move_out", [])
x.change(10, "op", "Cast")
x.reject([(x.d.hir, "use", [])], "missing exact binding")
x = trial("array_of_mut_refs_1330", 6, 17)
x.wording("element 1", "element 0", 0)
x.wording("*b", "*a", 1)
x = trial("known_bugs/1732_stored_loan_kinds", 10, 15)
x.wording("copy of r", "copy of other", 0)
x.wording("x[0]", "x[1]", 1)
x.change(12, "copy_type", False)
x = trial("approx_loop_nested_853", 3, 21)
x.change(11, "callee", "wrong")
members = x.d.hir["member_expr"]
span = x.b.site(28)["callsite"]
array, = (r for r in x.d.hir["product_expr"] if list(r[:2]) == span)
swapped = [(*r[:6], 1-r[6]) if r[4:6] == array[4:6] else r for r in members]
x.reject([(x.d.hir, "member_expr", swapped)], "other nested vector at that index")
items = [next(r for r in x.raw["events"] if r == x.b.events[j]) for j in (21, 22)]
x.reject([(items[0], "ordinal", 1), (items[1], "ordinal", 0)], "swapped valid MIR ordinals")
x.wording("grid[0]", "grid[1]")
x.wording("vec!", "format!")
x = trial("approx_element_ref_689", 3, 62)
x.wording("Box::new", "Box::pin")
x.change(60, "callee", "other")
x.reject([(x.d.hir, "application", [])], "missing maker")
x = trial("arm_local_lender_outer_holder_1498", 7, 22)
x.wording("immutable reference", "mutable reference")
x.wording("as_str", "as_mut_str")
x = trial("for_destructure_1390", 6, 332)
x.change(323, "move_out", [])
x.change(328, "ordinal", 0)
x.change(325, "callee", "other")
x.wording("nest[0].0.0", "nest[0].0.1")
x.wording("nest[0].0.1", "nest[0].1")
x.wording("nest[0].1", "nest[0].0")
x = trial("literal_holds_refs_1433", 3, 87)
x.wording("first field", "second field", 0)
x.wording("second field", "first field", 2)
x.wording("shared[0].1", "shared[0].0", 3)
x.change(84, "ordinal", 1)
x.change(81, "kind", "Fake(Shallow)")
x = trial("read_through_element_ref", 6, 36)
x.wording("field r", "field q", 0)
x.wording("hs[0].r", "hs[0].q", 1)
x.change(25, "region", x.b.events[27]["region"])
x = trial("struct_literal_moves_1143", 24, 8)
x.wording("field name", "field other", 0)
x.wording("v5[0].name", "v5[0].other", 2)
x.change(3, "move_out", [])
x = trial("edition2024/progen_1906_1127_17_oracle_moved", 8, 81)
x.wording("p.b", "p.a", 0)
x.wording("o.is_some() is true", "o.is_some() is false", 1)
x.change(78, "fields", ["a"])
summary()
