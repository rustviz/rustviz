"""Each return path, including the constants and the copyable containers."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_calls import call
from rv3_returns import returns


def trial(f, o, n):
    x = Trial(returns, f, o, n)
    b = x.b
    for j, (target, *_) in enumerate(x.claim[1]):
        if any(t[0] == target for t in x.claim[1][:j]):
            continue
        x.detach(j)
        m = x.d.marks[target]
        x.reject([(x.d.marks, target, replace(m, role="line"))], "mark")
        if m.role == "arrow":
            x.reject([(x.d.marks, target, replace(m, symbols=(m.symbols[0], "other")))], "wrong destination")
    x.reject([(x.d.hir, "body", [])], "wrong body")
    return x


def leaf(f, o, n):
    x = trial(f, o, n)
    b = x.b
    e = b.events[n]
    maker = b.definition(n)
    issue = only(b.peers(b.events[maker]["at"], "Borrow"))
    put = only(b.peers(e["at"], "Assignment"))
    a = b.events[put]["aggregate"]
    assert x.claim[2] == "reference supplied to a returned member"
    x.change(n, "move_out", [])
    x.change(n, "ordinal", a["arity"])
    x.change(n, "type", "()")
    x.change(n, "copy_type", not e["copy_type"])
    x.change(maker, "op", "Use")
    x.change(maker, "auto_ref", False)
    x.change(issue, "kind", "Mut { kind: TwoPhaseBorrow }")
    q = b.events[issue]
    x.change(issue, "place", dict(q["place"], projection=[]))
    x.change(issue, "store", dict(local=0, projection=[]))
    table = b.raw["inferred" if q["loan"] is None else "indexed"]
    x.reject([(table, str(q["region"]), "")], "reference not live")
    if q["loan"] is not None:
        x.change(issue, "loan", len(b.raw["loans"]))
    x.change(put, "type", "()")
    x.change(put, "place", dict(b.events[put]["place"], projection=[dict(field=0)]))
    if a["kind"] in ("tuple", "struct"):
        x.reject([(x.d.hir, "member_expr", [])], "no member expression")
    if a["kind"] == "struct":
        x.change(put, "aggregate", dict(a, fields=["foreign"] * a["arity"]))
    if a["kind"] == "enum":
        x.change(put, "aggregate", dict(a, variant=9))
    if b.root(q["place"]["local"]):
        x.reject([(x.d.hir, "use", [])], "no resolved use")
    return x


x = leaf("alias_d_copy", 7, 11)
x.wording("*c", "*d")
x.wording("field a", "field b")
x = trial("alias_d_copy", 7, 10)
x.wording("*c", "*d", 0)
x.wording("*d", "*c", 1)
x.change(12, "move_out", [])
agg = "borrow_through_aggregate_1340"
x = leaf(agg, 22, 6)
x.wording("Some payload", "Ok payload")
x.change(8, "move_out", [])
x.change(7, "aggregate", dict(x.b.events[7]["aggregate"], variant=0))
leaf(agg, 30, 6).wording("mutable", "immutable")
leaf("rv3_issues/1687_mut_elem_reborrowed_returned_tuple", 3, 6).wording("immutable", "mutable")
x = leaf(agg, 36, 10)
x.wording("trim", "len")
x.change(5, "callee", "wrong")
x.change(5, "successor", [0, 0])
x = trial(agg, 36, 9)
x.wording("second field", "first field", 1)
x.wording("trim", "len", 0)
x.reject([(x.d.hir, "literal", [])], "no constant here")
x.change(9, "aggregate", dict(x.b.events[9]["aggregate"], constants=[0]))
x = trial(agg, 24, 8)
x.wording("Ok payload", "Err payload", 0)
x.wording("second field", "first field", 1)
x.change(8, "move_out", [])
x.change(8, "ordinal", 1)
x = trial(agg, 24, 7)
x.change(6, "copy_type", False)
x.change(8, "move_out", [])
x.change(7, "aggregate", dict(x.b.events[7]["aggregate"], name="Err"))
leaf("pattern_ref_several_lenders", 3, 37).wording("else branch", "then branch")
leaf("shapes/v13_s27_slice_pattern_first_last", 3, 60).wording("2+ elements", "0 elements")
held = "known_bugs/1689_kept_field_loans"
x = leaf(held, 18, 16)
x.wording("f’s result", "g’s result")
x.change(9, "callable", "FnMut")
x.change(9, "callee", "other")
x.change(8, "aggregate", dict(x.b.events[8]["aggregate"], arity=1))
x.change(10, "move_out", [])
x.change(11, "move_out", [])
assert all(n not in x.claim[0] for n in (6, 7, 8, 10, 11))
x = trial(held, 66, 17)
x.wording("first field", "second field", 0)
x.wording("second field", "first field", 1)
x.change(15, "move_out", [])
x.change(16, "move_out", [])
x.change(18, "copy_type", False)
split = "combos/split_mut_method_returns_disjoint_refs_from_one_self"
x = leaf(split, 7, 12)
x.wording("self.a", "self.b")
x.wording("first field", "second field")
x.change(1, "fields", ["b"])
x.change(1, "place", dict(local=1, projection=["deref", dict(field=1)]))
x.reject([(x.d.hir, "address", [])], "no explicit borrow")
x.reject([(x.d.hir, "field", [])], "no field access")
x = trial(split, 7, 11)
x.change(5, "loan", 0)
x.wording("self.b", "self.a", 2)
x = leaf("borrow_struct_field_overwrite_call", 25, 8)
x.wording("self.s", "self.t")
x.change(2, "auto_ref", False)

# A previously proved transfer and an independently proven literal
# can complete a returned tuple even when no Move was open.
for file, owner, n in (("issue_1909_aggregate_move", 3, 3),
                       ("combos/nested_match_scrutinee_temps_drop_inner_first", 8, 5),
                       (agg, 15, 5), ("struct_literal_moves_1143", 40, 8)):
    x = Trial(returns, file, owner, n)
    j = len(x.claim[1]) - 1
    for k in range(j + 1):
        x.detach(k)
    x.wording("first field", "second field", 0)
    x.wording("second field", "first field", j)
    if j == 2:
        x.wording("moved", "copied", 1)
    x.reject([(x.d.hir, "member_expr", [])], "no literal slot")
    x.reject([(x.d.hir, "literal", [])], "no literal")
    x.change(n + 1, "ordinal", 1)
summary()
