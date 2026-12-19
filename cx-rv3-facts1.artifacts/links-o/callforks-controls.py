"""Two cuts, one on an actual call edge. Require both with either citation key."""
from observe_case import Trial, replace, summary
from rv3_borrows import issue_store
from rv3_calls import call
from rv3_end_origins import switch
from rv3_link_branch_ends import decision
from rv3_link_o_callforks import run
from rv3_observe import READS, only


def trial(name, owner, i, index):
    a = Trial(run, name, owner, index, expect="loan ends at test and on opposite call return")
    b = a.b
    n, j = a.claim[0]
    assert switch(b, n) and not switch(b, j)
    q, skip, finish = (b.events[x] for x in (i, n, j))
    k = skip["at"][0]
    bb = b.blocks[k]
    x = skip["successor"]
    take = only(t for t in bb["targets"] if t != x)
    op, producer = decision(b, k, x[0])[1]
    a.change(op, "op", "Use")
    a.change(producer, "type", "different")
    a.reject([(bb, "tested", q["store"])], "different test")
    a.reject([(bb, "checked", False)], "unchecked terminator")
    a.reject([(bb, "checked_targets", [x])], "unchecked leg")
    a.reject([(bb, "targets", [x, x])], "collapsed alternatives")
    a.reject([(b.blocks[x[0]], "real", False)], "imaginary target")
    a.change(n, "successor", take)
    a.change(n, "at", finish["at"])
    a.change(j, "at", skip["at"])
    a.change(j, "successor", x)
    for cut in (n, j):
        e = b.events[cut]
        a.change(cut, "place", q["store"])
        a.change(cut, "imaginary", True)
        a.reject([(b.raw, "region_exits", [v for v in b.raw["region_exits"]
                                           if v != [e["successor"], q["loan"]]])], "missing cut")
    c = call(b, j)
    a.change(c.result, "op", "Use")
    a.change(c.result, "successor", x)
    a.change(c.result, "callee", "another")
    a.reject([(c.block, "checked_targets", [])], "unchecked call")
    a.reject([(c.block, "targets", c.block["targets"] + [x])], "additional continuation")
    if take[0] != finish["at"][0]:
        branch = b.blocks[take[0]]
        a.reject([(branch, "targets", [take])], "cycle on opposite path")
        a.reject([(branch, "targets", branch["targets"] + [x])], "bypass opposite call")
    if c.site["macros"]:
        a.reject([(c.site, "macros", [])], "missing expansion")
    else:
        a.reject([(b.d.hir, "application", [])], "missing call")
    a.change(i, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
    a.change(i, "store", dict(local=0, projection=[]))
    a.change(i, "place", q["store"])
    a.change(i, "region", 999999)
    a.change(issue_store(b, i), "op", "Use")
    a.reject([(b.raw["loans"][q["loan"]], "store", q["place"])], "wrong holder")
    a.reject([(b.raw["indexed"], str(q["region"]), "")], "region missing")
    a.reject([(b.d.hir, "use", [])], "place resolution")
    if q["k"] == "Reservation":
        act = only(n for n in b.kind["Activation"] if b.events[n]["loan"] == q["loan"])
        a.change(act, "at", q["at"])
        a.change(act, "place", q["store"])
        a.reject([(b.raw["loans"][q["loan"]], "activate", q["at"])], "different activation")
    else:
        a.reject([(b.d.hir, "address", [])], "borrow expression")
    if b.root(q["store"]["local"]):
        a.reject([(b.d.hir, "initializer", [])], "holder initializer")
        a.wording("created for ", "created for wrong ", 0)
        last = only(t for t in b.kind["ReferenceLastUse"] if b.events[t]["place"] == q["store"])
        a.change(last, "also_defines", True)
        transfer = only(b.peers(b.events[last]["at"], READS, q["store"]))
        branch = only(b.peers(skip["at"], "ReferenceBranch", q["store"]))
        if branch is not None:
            a.change(branch, "successor", take)
            a.change(branch, "imaginary", True)
        if transfer is not None:
            a.change(transfer, "op", "Call")
            a.change(transfer, "type", "&Other")
            write = only(b.peers(b.events[last]["at"], "Assignment"))
            a.change(write, "op", "Ref")
            if b.events[transfer]["k"] == "Move":
                a.change(transfer, "move_out", [])
                init = only(b.defs[b.events[producer]["input"]["local"]])
                a.change(init, "aggregate", dict(b.events[init]["aggregate"], name="None"))
        else:
            inner = only(b.peers(b.events[last]["at"], "Borrow"))
            a.change(inner, "store", q["store"])
    a.detach(0)
    z = a.claim[1][0][0]
    m = b.d.marks[z]
    a.reject([(b.d.marks, z, replace(m, role="call"))], "wrong role")
    a.reject([(b.d.marks, z, replace(m, words=[w + " " + w for w in m.words]))], "duplicate")
    for suffix in ("", " on one path", " when the call returns"):
        a.wording(" on both paths.", suffix + ".", 0)
    a.wording("mutable borrow", "unique borrow", 0)
    a.wording(" ends", " starts", 0)
    a.wording("The ", "On this path, the ", 0)
    return a


trial("one_line_arm_join_leg_1321", 3, 2, 11).wording("r2 ends", "other ends", 0)
trial("one_line_arm_join_leg_1321", 4, 2, 20)
trial("one_line_arm_ref_end_1277", 3, 5, 10)
trial("one_line_arm_ref_end_1277", 4, 2, 56)
trial("edition2024/fork_edge_places_1884", 11, 2, 16).wording("of *s", "of s", 0)
trial("iflet_one_line_ref_binding", 3, 4, 54)
trial("match_on_borrow_binding_1235", 6, 1, 19)
trial("one_line_join_below_1392", 8, 4, 23).wording("of s", "of t", 0)
trial("one_line_join_below_1392", 8, 8, 33).wording("of t", "of s", 0)
trial("rv3_issues/1572_oneline_if_end_order_b", 3, 2, 20)
trial("rv3_issues/1695_mut_read_then_oneline_if", 3, 3, 29).wording("created for r", "created for push", 0)
trial("edition2024/progen_1906_2711_39_invalid_state", 3, 16, 31)
summary()
