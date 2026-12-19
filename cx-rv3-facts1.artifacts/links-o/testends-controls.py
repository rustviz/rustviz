"""Challenge the NLL cut, the preceding HIR test and its selected operand."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_borrows import issue_store
from rv3_calls import call
from rv3_link_branch_ends import decision
from rv3_link_o_arrivals import earlier_none
from rv3_link_o_testends import run
from rv3_paths import outcomes
from rv3_transfers import using


def check(name, owner, n, mode, word):
    x = Trial(run, name, owner, n, expect="loan ends in " + mode)
    b = x.b
    e = b.events[n]
    i = only(j for j in b.kind["Borrow"] if b.events[j]["loan"] == e["loan"])
    q = b.events[i]
    a = issue_store(b, i)
    target = x.claim[1][0][0]
    m = b.by_target[target].m
    x.detach(0)
    x.wording(" ends", " continues", 0)
    x.wording("mutable", "other", 0)
    x.wording(word, "unknown", 0)
    x.reject([(b.d.stroke_lanes, m.id, "wrong")], "wrong stroke")
    for key, val in (("role", "call"), ("lane", ""), ("end", m.end + 1),
                     ("endpoints", m.endpoints[::-1]), ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{key: val}))], key)
    h = b.owner, m.lane.split("/")[-1]
    leg = x.d.legs[h]
    x.reject([(x.d.legs, h, (*leg[:-1], "else"))], "other branch")
    if "/" in m.lane:
        outer = b.owner, m.lane.split("/")[0]
        x.reject([(x.d.legs, outer, (0, 1, *x.d.legs[outer][2:]))], "other nesting")
    for obj in ["use", "definition", "binding"]:
        x.reject([(x.d.hir, obj, [])], obj)
    if q["fields"]:
        x.change(i, "fields", ["other"])
        x.reject([(x.d.hir, "field", [])], "different member")
    x.change(i, "region", 999999)
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(i, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
    x.change(a, "op", "Use")
    x.change(a, "type", "&Other")
    x.change(n, "place", q["store"])
    x.change(n, "imaginary", True)
    x.change(n, "successor", [0, 0])
    x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "other loan")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "no live path")
    x.reject([(b.raw, "region_exits", [v for v in b.raw["region_exits"]
                                      if v != [e["successor"], e["loan"]]])], "no exit")
    for case in outcomes(b, e["at"][0]):
        read, made = decision(b, *case[2:4])[1]
        x.change(read, "ordinal", 2)
        x.change(read, "copy_type", False)
        x.change(read, "op", "Call")
        if case[0] == "variant":
            x.change(made, "op", "Use")
            x.change(made, "variants", [])
    if leg[-1] == "if":
        x.reject([(x.d.hir, "test", [])], "wrong condition")
    if mode == pattern:
        w = only(b.peers(e["at"], "Assignment"))
        v = b.v[b.events[w]["place"]["local"]]
        x.reject([(v["pattern"], "span", [0, 1])], "different pattern")
        x.change(w, "type", "Other")
        x.change(w, "op", "Other")
        u = using(b, w)
        if u is not None:
            x.change(u, "place", dict(local=b.events[u]["place"]["local"], projection=[]))
            x.change(u, "ordinal", 1)
    else:
        if mode == guard:
            x.reject([(x.d.hir, "guard", [])], "other guard")
        c = call(b, n)
        x.change(c.result, "successor", [0, 0])
        x.change(c.result, "callee", "some::other")
        x.reject([(c.block, "call_source", "OverloadedOperator")], "implicit")
    return x


pattern, condition, guard = "pattern binding", "later condition", "match guard"
check("unused_arm_binding_move_1503", 3, 10, pattern, "Some arm")
check("nested_arm_lender_end_1418", 7, 28, pattern, "c is true")
check("geometry_1907/rv3_1907_2711_20_arrow_along_leg", 4, 28, pattern, "Some arm")
check("edition2024/progen_1906_2711_remaining_03", 3, 37, pattern, "matching Some")
check("edition2024/chain_assigns_mut_ref_603", 3, 23, condition, "*r")
check("edition2024/chain_stores_borrow_1769", 5, 39, condition, "store_false")
check("edition2024/if_let_chain_field_write", 5, 32, condition, "r.name")
check("edition2024/if_let_chain_else_reads", 3, 33, condition, "contains").wording("matching Some", "matching None", 0)
check("rv3_closure_review", 7, 16, guard, "matches Err")
check("rv3_1954_inline_calls", 22, 29, guard, "flag is true")
check("rv3_1954_inline_calls", 10, 26, guard, "of calls")

# Paired Option proof remains responsible for both exits. Also exclude
# a Some binding after an is_some() test of this receiver proved false.
folder = base / sys.argv[1]
for p, k, n in (("edition2024/rv3_1935_11", 3, 21), ("head_boxed_in_comes_in_level_1499", 15, 33)):
    d = rb.Drawing(folder, folder / (p + ".rs.z"))
    b = Body(d, d.bodies[k], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[n]
    if n == 33:
        assert earlier_none(b, n, 26)
summary()
