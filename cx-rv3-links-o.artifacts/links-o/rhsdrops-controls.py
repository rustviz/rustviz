"""A replacement at a later close needs all three of RHS, store and actual Drop."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_link_branch_ends import decision
from rv3_link_o_rhsdrops import closing, run
from rv3_overwrites import same_place
from rv3_paths import outcomes, written_row
from rv3_transfers import using
from rv3_writes import written


def check(program, owner, i, *, pattern=False, path=None):
    form = "destructuring assignment" if pattern else "assignment"
    x = Trial(run, program, owner, i, expect="old value before multiline " + form)
    b = x.b
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    a = same_place(b, i)
    u = using(b, a)
    slot = b.events[u]["place"]
    right = slot["local"]
    edit = written(b, a)
    _, row, via = closing(b, i, a, edit)
    target = x.claim[1][0][0]
    m = b.by_target[target].m
    assert row == m.line > written_row(b, i)
    x.detach(0)
    x.wording(" value in ", " part of ", 0)
    for key, val in (("role", "call"), ("endpoints", m.endpoints[::-1]), ("end", m.end + 1),
                     ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{key: val}))], key)
    prev = written_row(b, i)
    x.reject([(x.d.marks, target, replace(m, line=prev, end=prev))], "wrong boundary")
    for tag in ("definition", "binding", "operation", "use"):
        x.reject([(x.d.hir, tag, [])], tag)
    x.reject([(b.site(i), "callsite", [0, 1])], "other LHS")
    x.reject([(b.v[right]["source"], "callsite", [0, 1])], "other RHS")
    x.reject([(b.v[l], "needs_drop", False)], "no glue")
    x.reject([(b.v[l], "ty", "other")], "lender type")
    if pattern:
        x.reject([(x.d.hir, "initializer", [])], "not this initializer")
        x.change(via[1], "op", "Ref")
        x.change(via[2], "move_out", [])
        x.change(via[2], "copy_type", True)
    else:
        h = b.d.hir["operation"]
        x.reject([(h, h.index(edit), (*edit[:10], edit[10], edit[11]-1, *edit[12:]))], "shorter RHS")
        x.reject([(h, h.index(edit), (*edit[:13], edit[13]-1, edit[14]))], "other end")
    for j in b.defs[right]:
        x.change(j, "type", "other")
        x.reject([(b.site(j), "callsite", [0, 1])], "outside RHS")
    for key in ("glue", "tracked", "replace", "drop_live"):
        x.change(i, key, False)
    for key in ("glue_paths", "initialized", "normal"):
        x.change(i, key, [])
    x.change(i, "absent", [*e["absent"], p])
    x.change(i, "place", slot)
    x.change(a, "op", "Ref")
    x.change(a, "place", slot)
    x.change(a, "repr", dict(b.events[a]["repr"], glue=False))
    x.change(u, "place", p)
    x.change(u, "copy_type", True)
    x.change(u, "move_out", [])
    x.change(u, "ordinal", 1)
    if path:
        x.wording(path, "other", 0)
        case = only(outcomes(b, e["at"][0]))
        test = decision(b, *case[2:4])
        x.change(test[1][0], "ordinal", 1)
        x.change(test[1][1], "type", "other")
    _, n = x.claim[0]
    at = b.events[n]["runtime"]
    g = only(v for v in b.raw["runtime_graph"] if v["bb"] == at[0])
    r = only(v for v in b.raw["runtime"] if v["runtime"] == at)
    for key, val in (("op", "goto"), ("targets", []), ("at", [-1, 0]), ("cleanup", True)):
        x.reject([(g, key, val)], "runtime block " + key)
    for key, val in (("guard", {"flag": 2}), ("glue", False), ("place", slot), ("type", "other"),
                     ("variant_gate", {"case": 9}), ("cleanup", True), ("fields", ["other"])):
        x.reject([(r, key, val)], "runtime " + key)


check("assign_block_reborrow_1486", 3, 52)
check("assign_branch_struct_fields_1483", 9, 86)
check("edition2024/assignment_replacements_p4", 12, 2)
check("edition2024/assignment_replacements_p4", 14, 12, path="exit is false")
check("rv3_1916_drop_holder_short_circuit_release", 9, 63)
check("move_evaluation_review", 10, 28)
check("loop_break_reassign_drop", 3, 58, path="i ==")
check("reassign_branch_value_1010", 4, 10)
check("destructuring_assign_block_1253", 3, 26, pattern=True)
check("destructuring_assign_branches_1253", 4, 29, pattern=True)
check("destructuring_assign_loop_1253", 4, 15, pattern=True)

folder = base / sys.argv[1]
for p, k, n in (("rv3_1916_drop_holder_short_circuit_release", 9, 27),
                ("edition2024/assignment_review_p4", 23, 25), ("d2_projected_drop_outcomes", 10, 10)):
    d = rb.Drawing(folder, folder / (p + ".rs.z"))
    b = Body(d, d.bodies[k], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[n]
summary()
