"""Require a return into the tested slot and the exact payload transfer."""
from dataclasses import replace
from observe_case import Trial, summary
from rv3_link_payloads import returned_payloads, returned


def trial(file, owner, index):
    a = Trial(returned_payloads, file, owner, index)
    b = a.b
    i, n, *extra = a.claim[0]
    read = b.events[n]
    c = returned(b, n)
    j = c.result
    select, test = b.placements[b.reasons[index][0]]["via"][-2:]
    assert extra in ([], [j])
    assert b.events[test]["input"] == b.events[j]["place"]
    a.detach(0)
    a.detach(1)
    a.change(i, "type", "char")
    a.change(i, "op", "Cast")
    a.change(n, "fields", ["1"])
    a.change(n, "ordinal", 1)
    a.change(n, "copy_type", not read["copy_type"])
    if read["k"] == "Move":
        a.change(n, "move_out", [])
    p = read["place"]
    a.change(n, "place", dict(p, projection=[p["projection"][0], dict(field=1)]))
    a.change(n, "place", dict(p, projection=[dict(downcast=999), dict(field=0)]))
    a.change(j, "place", dict(local=0, projection=[]))
    a.change(j, "successor", [0, 0])
    a.change(j, "type", "char")
    a.change(j, "callee", "other")
    a.change(j, "arity", 999)
    a.change(select, "ordinal", 1)
    a.change(test, "input", dict(local=0, projection=[]))
    a.change(test, "variants", [])
    v = b.v[b.events[i]["place"]["local"]]
    a.reject([(v, "names", [])], "missing debug name")
    a.reject([(v, "pattern", dict(v["pattern"], span=[0, 1]))], "not a pattern binding")
    a.reject([(v, "copy_type", not v["copy_type"])], "different destination type")
    a.reject([(b.d.hir, "binding", [])], "missing HIR binding")
    a.reject([(b.d.hir, "application", [])], "missing HIR call")
    a.reject([(b.d.hir, "application", [*b.d.hir["application"], c.written])], "ambiguous HIR call")
    a.reject([(b.blocks[b.events[select]["at"][0]], "switch", [])], "missing variant test")
    h = a.claim[1][1][0]
    m = b.d.marks[h]
    a.reject([(b.d.marks, h, replace(m, endpoints=("other", m.endpoints[1])))], "different arrow origin")
    return a


a = trial("arm_one_line_borrow_return_710", 3, 32)
a.wording("Some arm", "None arm")
a.wording("immutable reference copied", "mutable reference moved", 0)
a.wording("get’s result", "first’s result", 1)
a = trial("approx_loop_nested_853", 3, 170)
a.wording("value moved", "value copied", 0)
a.wording("pop’s result", "last’s result", 1)
a = trial("cursor_as_mut_2023", 5, 16)
a.wording("mutable reference moved", "immutable reference copied", 0)
a.wording("as_mut’s result", "as_ref’s result", 1)
a = trial("box_deref_call_lender_1505", 15, 57)
a.reject([(a.d.hir, "failure", [])], "no let-else block")
a.reject([(a.d.hir, "initializer", [])], "wrong initializer")
a.wording("x3", "x2", 0)
a = trial("combos/let_else_drops_refcell_temp_before_else", 4, 68)
a.wording("a copy from", "a reference to", 0)
a = trial("scrutinee_temp_split_1386", 13, 25)
a.wording("String in", "String beside", 0)
a.wording("make_opt’s result", "make_res’s result", 1)
a.wording("r.len() > 3", "r.len() > 2")
a = trial("scrutinee_temp_split_1386", 15, 3)
a.wording("Ok arm", "Err arm")
a.wording("Ok payload", "Err payload", 0)
a = trial("let_else_repoint_unused_1579", 3, 20)
a.wording("first’s result", "last’s result", 1)
a = trial("nfix1_neon_p03_callee_name", 5, 23)
a.wording("Vacant arm", "Occupied arm")
a.wording("Vacant payload", "Occupied payload", 0)
a = trial("known_bugs/1642_projected_branch_writes", 5, 95)
a.wording("black_box’s result", "black_box2’s result", 0)
a = trial("rv3_issues/1782_iflet_else_same_name_b", 3, 34)
a.wording("Some part", "None part", 0)
a.wording("Some arm", "None arm", 1)
summary()
