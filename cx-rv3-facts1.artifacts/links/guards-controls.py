"""The shared guard slot, its scrutinee and the normal outcome."""
from dataclasses import replace
from observe_case import Trial, summary
from rv3_link_guards import guard_views


def trial(file, owner, n):
    a = Trial(guard_views, file, owner, n)
    b = a.b
    end = b.events[n]["k"] == "LoanEnd"
    via = b.placements[b.reasons[n][0]]["via"]
    i, assign, view = via[:3] if end else a.claim[0]
    q = b.events[i]
    assert b.events[view]["k"] == "GuardView"
    a.detach(0)
    a.change(i, "kind", "Fake(Shallow)")
    a.change(i, "place", dict(local=0, projection=[]))
    a.change(i, "store", dict(local=0, projection=[]))
    a.change(assign, "op", "Use")
    a.change(assign, "type", "&u8")
    v = b.v[q["store"]["local"]]
    for prop in ["guard_ref", "immutable_ref", "ref"]:
        a.reject([(v, prop, False)], prop)
    a.reject([(v, "names", [])], "missing guard binding")
    a.reject([(b.d.hir, "guard", [])], "missing guard")
    a.reject([(b.d.hir, "binding", [])], "missing pattern")
    a.reject([(b.raw["loans"][q["loan"]], "place", dict(local=0, projection=[]))], "wrong lender")
    if q["fields"]:
        a.change(i, "fields", ["unrelated"])
    if not end and via:
        read, definition = via
        a.change(read, "ordinal", 1)
        a.change(definition, "op", "Use")
        a.change(definition, "variants", [])
        a.reject([(b.blocks[b.events[read]["at"][0]], "switch", [])], "missing enum switch")
    if end:
        a.detach(1)
        e = b.events[n]
        a.change(n, "imaginary", True)
        a.change(n, "place", dict(local=0, projection=[]))
        a.reject([(b.raw, "region_exits", [u for u in b.raw["region_exits"]
                                          if u != [e["successor"], e["loan"]]])], "missing exit")
        a.wording("guard", "body", 0)
    return a


def sibling(a, j, lane):
    marks = a.d.marks
    n = a.claim[1][j][0]
    a.reject([(marks, n, replace(marks[n], lane=lane))], "wrong match arm")


arms = "arm_join_boundaries_1966"
a = trial(arms, 12, 9)
a.wording("Some arm", "None arm")
a.wording("String in input", "String in other")
a.wording("for binding", "for next")
sibling(a, 0, "17.1")
a = trial(arms, 12, 19)
a.wording("flag is true", "flag is false", 1)
sibling(a, 1, "17.1")
a.change(14, "ordinal", 1)
a.change(12, "type", "i32")
a = trial(arms, 12, 15)
a.wording("ends when flag is false", "ends when flag is true", 1)
a.wording("continues when flag is true", "continues when flag is false", 1)
a.change(19, "imaginary", True)
a.reject([(a.b.blocks[6], "targets", [[5, 0]])], "wrong fallback")
sibling(a, 1, "17.0")
a = trial("branch_extended_temp_1397", 12, 22)
a.wording("Some part of o", "None part of o", 0)
a.wording("n > 0", "n < 0", 1)
a = trial("combos/ast_fold_or_pat_guard_and_unwind_drop", 15, 8)
a.wording("Sub arm", "Add arm")
a.wording("first field of Sub", "second field of Sub")
a.wording("for a", "for b")
a = trial("combos/generic_at_bind_with_guard_copies_only_if_copy", 3, 14)
a.wording("pair.0", "pair.1")
a = trial("combos/guard_with_rest_pat_partial_move", 7, 2)
a.wording("job.name", "job.priority")
a = trial("combos/guard_borrows_one_field_body_mutates_disjoint", 6, 5)
a.wording("key", "val")
a = trial("combos/enum_ref_mut_forbidden_in_guard_allowed_in_body", 9, 9)
a.wording("Text arm", "Empty arm")
a.wording("guard", "body")
a = trial("combos/continue_inside_guarded_match_arm_in_loop", 3, 35)
a.wording("matching Some", "matching None")
a = trial("combos/nested_match_guard_before_range_inner", 3, 42)
a.wording("for x", "for y", 0)
a.wording("boost is false", "boost is true", 1)
a.change(37, "kind", "Shared")
a.reject([(a.b.raw["loans"][3], "kind", "Shared")], "other real loan on edge")
summary()
