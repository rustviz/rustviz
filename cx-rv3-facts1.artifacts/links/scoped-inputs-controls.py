"""Protect all three clauses and both cuts on each path."""
from observe_case import Trial, replace, summary
from rv3_link_scoped_inputs import reading, scoped_inputs


def one(f, o, i, event, left, right):
    t = Trial(scoped_inputs, f, o, event)
    b = t.b
    ph, last, hit = reading(b, i)
    assert event in ph.cuts() and hit == t.claim[1][0] and hit[1][1] == hit[2][1] == 3
    t.detach(0)
    t.wording(left, right, 0)
    t.wording("direct use", "indirect use", 0)
    t.wording("mutabl", "immutabl", 0)
    t.wording(ph.invoke.function, "other", 0)
    t.wording("ends", "starts", 0)
    k = hit[0]
    m = t.d.marks[k]
    t.reject([(t.d.marks, k, replace(m, role="call"))], "wrong role")
    t.reject([(t.d.marks, k, replace(m, endpoints=("other", None)))], "other column")
    t.reject([(t.d.hir, "use", [])], "no use")
    t.reject([(t.d.hir, "argument", [])], "no argument")
    t.reject([(t.d.hir, "application", [])], "no application")
    t.reject([(b.v[b.events[i]["place"]["local"]], "immutable_ref", True)], "shared input")
    t.change(i, "kind", "Mut { kind: Default }")
    t.change(i, "region", 99999)
    t.change(ph.store, "auto_ref", False)
    t.change(last, "also_defines", True)
    t.change(last, "place", dict(local=0, projection=[]))
    t.change(ph.activate, "place", dict(local=0, projection=[]))
    t.change(ph.move, "move_out", [])
    t.change(ph.move, "ordinal", 0)
    t.change(ph.end, "imaginary", True)
    t.change(ph.invoke.result, "callee", "other")
    loan = b.raw["loans"][b.events[i]["loan"]]
    t.reject([(loan, "activate", loan["at"])], "wrong activation point")
    t.reject([(b.raw, "region_exits", [])], "no return exit")


one("edition2024/chain_multiline_split_1291", 8, 23, 23, "matching Some", "matching None")
branch = "edition2024/else_if_ended_borrow_join_1326"
one(branch, 6, 20, 0, "c is true", "c is false")
one(branch, 6, 30, 1, "c is false", "c is true")
one(branch, 8, 20, 21, "go is false", "go is true")
one(branch, 8, 30, 34, "go is false", "go is true")
one(branch, 9, 27, 27, "n == 0", "n == 1")
one("ended_borrow_join_legs_1370", 12, 16, 20, "b is true", "b is false")
one("ended_borrow_join_legs_1370", 12, 26, 26, "b is false", "b is true")
one("fork_release_marks_1884", 5, 11, 15, "flag is true", "flag is false")
one("fork_release_marks_1884", 9, 12, 13, "flag is true", "flag is false")
one("fork_release_marks_1884", 18, 21, 1, "flag is true", "flag is false")
one("ref_end_on_other_path_1425", 9, 12, 16, "c is true", "c is false")
one("shapes/v13b_f13_mem_take_field", 8, 32, 32, "? succeeds", "? fails")
summary()
