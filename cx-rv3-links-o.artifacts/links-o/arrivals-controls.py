"""Select the HIR pattern, its real switch edge and the NLL exit separately."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_borrows import issue_store
from rv3_link_o_arrivals import arm, earlier_none, run, selected
from rv3_paths import outcomes


def trial(name, owner, n, mode):
    x = Trial(run, name, owner, n, expect="loan ends at arm entry, " + mode)
    b = x.b
    e = b.events[n]
    i = only(j for j in b.kind["Borrow"] if b.events[j]["loan"] == e["loan"])
    q = b.events[i]
    a = issue_store(b, i)
    assert x.claim[0] == (n,)
    target = x.claim[1][0][0]
    m = b.by_target[target].m
    leg = arm(b, n, m)
    case, steps = only((c, p[2]) for c in outcomes(b, e["at"][0]) if (p := selected(b, n, m, leg, c)))
    x.detach(0)
    x.reject([(b.d.stroke_lanes, m.id, "99999.1")], "unrelated stroke")
    for k, v in (("role", "call"), ("lane", ""), ("end", m.end+1), ("endpoints", m.endpoints[::-1]),
                 ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{k: v}))], k)
    x.reject([(x.d.legs, (b.owner, m.lane.split("/")[-1]), (*leg[:2], 99999, *leg[3:]))], "arm start")
    x.wording(" ends", " continues", 0)
    x.wording("immutable" if q["kind"] == "Shared" else "mutable", "invalid", 0)
    x.change(i, "region", 999999)
    x.change(i, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(a, "op", "Use")
    x.change(n, "place", q["store"])
    x.change(n, "imaginary", True)
    x.change(n, "successor", [0, 0])
    x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "other loan")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "no live path")
    x.reject([(b.raw, "region_exits", [v for v in b.raw["region_exits"]
                                       if v != [e["successor"], e["loan"]]])], "no release")
    k, to = case[2:4]
    block = b.blocks[k]
    x.reject([(block, "tested", None)], "different switch")
    x.reject([(block, "switch", [])], "no dispatch")
    x.reject([(b.blocks[e["at"][0]], "targets", [e["successor"], [0, 0]])], "second path")
    x.change(steps[0], "op", "Call")
    x.change(steps[0], "ordinal", 2)
    x.change(steps[0], "copy_type", False)
    if mode == "integer pattern":
        x.reject([(block, "otherwise", to)], "shared wildcard")
        x.change(steps[0], "type", "bool")
        x.wording("0 arm", "1 arm", 0)
    elif mode == "empty slice":
        x.change(steps[1], "operator", "Ne")
        x.wording("is empty", "is nonempty", 0)
    else:
        x.change(steps[1], "op", "Use")
        x.change(steps[1], "variants", [])
        x.reject([(x.d.hir, "test", [])], "not a test")
        x.wording("Some", "None", 0)
    return x


small = "edition2024/progen_1906_1127_06_borrow_kind_mismatch"
trial(small, 3, 49, "empty slice").wording("L5", "L4", 0)
trial("arm_local_lender_outer_holder_1498", 7, 54, "empty slice").wording("of s2", "of s1", 0)
trial("branch_mut_lend_move_1132", 4, 8, "integer pattern").wording("for r", "for t", 0)
trial("for_break_borrow_end", 3, 262, "integer pattern")
trial("closure_in_arm_nested_if_1528", 5, 13, "Some pattern").wording("c is true and ", "", 0)
trial("edition2024/chain_assigns_call_ref_1068", 4, 16, "Some pattern").wording("for r", "for t", 0)
# False on o.is_some() then Some on o.as_ref() without any change to o.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "head_boxed_in_comes_in_level_1499.rs.z")
b = Body(d, d.bodies[15], list(pointer_targets(d)))
run(b)
for n in (29, 33):
    assert earlier_none(b, n, 26) and not b.reasons[n]
# The same arm and row also contain a second end of b for formatting.
d = rb.Drawing(folder, folder / "loan_returned_in_one_arm_1417.rs.z")
b = Body(d, d.bodies[5], list(pointer_targets(d)))
run(b)
assert not b.reasons[23]
summary()
