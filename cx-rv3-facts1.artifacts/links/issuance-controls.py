"""Run from the repository root with PYTHONPATH pointing to the checker artifacts."""
from observe_case import Trial, only, replace, summary
from rv3_link_issuance import starts


def trial(stem, owner, issue, store, old, new):
    a = Trial(starts, stem, owner, issue)
    assert a.claim[0] == (issue, store)
    a.detach(0)
    a.wording(old, new, 0)
    a.change(issue, "kind", "Shared" if a.b.events[issue]["kind"] != "Shared" else "Mut { kind: Default }")
    a.change(issue, "store", dict(local=0, projection=[]))
    if a.b.events[issue]["loan"] is not None:
        a.change(issue, "region", 999999)
    a.change(store, "op", "Use")
    a.change(store, "type", "&'?1 str")
    event = a.b.events[issue]
    slot = event["store"]["local"]
    a.reject([(a.b.v[slot], "user", True)], "named recipient")
    a.reject([(a.b.v[slot], "copy_type", not a.b.v[slot]["copy_type"])], "Copy status")
    mark = a.claim[1][0][0]
    m = a.d.marks[mark]
    a.reject([(a.d.marks, mark, replace(m, role="call"))], "role")
    a.reject([(a.d.marks, mark, replace(m, endpoints=("wrong", None)))], "unrelated endpoint")
    a.reject([(a.d.marks, mark, replace(m, end=m.line + 1))], "spans another row")
    lo, hi = a.b.site(issue)["span"]
    uses = a.d.hir["use"]
    pos = only(i for i, u in enumerate(uses) if u[4] == a.b.owner and lo <= u[0] < u[1] <= hi)
    u = uses[pos]
    a.reject([(uses, pos, (*u[:5], 0, 1, *u[7:]))], "other HIR definition")
    if event["loan"] is not None:
        entry = a.raw["loans"][event["loan"]]
        a.reject([(entry, "place", dict(local=0, projection=[]))], "wrong borrowed place")
        a.reject([(entry, "at", [0, 9999])], "wrong issue point")
        a.reject([(entry, "loan", 9999)], "loan identity")
    else:
        a.change(issue, "loan", 0)
    return a


a = trial("aggregate_alias_1657", 5, 1, 2, "immutable", "mutable")
a.reject([(a.d.hir, "address", [])], "missing address")
a = trial("aggregate_alias_1657", 13, 6, 7, "*a", "a")
a.change(6, "place", dict(local=3, projection=[]))
a = trial("adapter_loops_on_mut_1066", 14, 72, 73, "requires mut on p", "requires mut on q")
a.reject([(a.d.hir, "editable", [])], "mutability of lender")
a = trial("combos/custom_drop_forbids_destr_assign_struct_unpack", 9, 3, 4, "p.a", "p.b")
a.change(3, "fields", ["b"])
a.reject([(a.d.hir, "field", [])], "other field use")
a.reject([(a.d.members[a.d.marks[a.claim[1][0][0]].binding], (0,), "b")], "other field slot")
a = trial("aggregate_hold_end_1941", 13, 10, 11, "flag is true", "flag is false")
a.reject([(a.raw["blocks"][3], "switch", [["0", 4]]),
          (a.raw["blocks"][3], "otherwise", 5)], "opposite MIR edge")
a = trial("rv3_issues/1662_cond_tuple_element_lenders", 3, 22, 28, "*r", "r")
a.reject([(a.raw["inferred"], "13", "bb99[0]}")], "no inferred region")
a = trial("fubatch2_guard_copies_ref_1068", 3, 43, 46, "Some arm", "None arm")
a.reject([(a.d.hir, "guard", [])], "without the guard")
a = trial("edition2024/chain_stores_borrow_1769", 5, 20, 21, "Some arm", "None arm")
a.reject([(a.raw["blocks"][5], "tested", dict(local=0, projection=[]))], "absent chain test")
a = trial("field_arms_lenders_assign_1402", 15, 12, 18, "c is true", "c is false")
a.change(19, "also_defines", True)
a.wording("*t", "t", 0)
a = Trial(starts, "aggregate_hold_end_1941", 24, 20)
assert a.claim[1] == [(749, [2, 1], [2, 1])]
assert [a.b.conclusions[i][1] for i in a.b.reasons[29]] == [[(749, [0, 1], [0, 1])]]
a.wording("flag is true", "flag is false", 0)
a = Trial(starts, "issue_1909_review_exits", 5, 4)
assert a.claim[0] == (4,) and not a.b.reasons[5]
a.wording("tests true", "tests false", 0)
a.change(5, "op", "Use")
a.detach(0)
summary()

from observe_case import Body, base, rb, pointer_targets, sys

for stem, owner, events in [
    ("field_lenders_1354", 13, [1, 2, 31, 32]),
    ("branch_holder_lenders_1404", 9, [490, 491, 494, 495]),
]:
    directory = base / sys.argv[1]
    d = rb.Drawing(directory, directory / (stem + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    starts(b)
    for n in events:
        assert not b.rows[n]["rule"] and not b.reasons[n]
    print("ambiguous at lender", stem, owner, events)
