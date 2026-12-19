"""A direct call adjustment, a written address and a second Ref get different receipts."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_ref_inputs import ref_inputs


def trial(name, owner, n):
    x = Trial(ref_inputs, name, owner, n)
    b = x.b
    i, a, *child, move = x.claim[0]
    result, = b.placements[b.reasons[n][0]]["via"]
    q = b.events[i]
    nr = x.claim[1][0][0]
    m = x.d.marks[nr]
    x.detach(0)
    x.reject([(x.d.marks, nr, replace(m, role="fn"))], "role")
    x.reject([(x.d.marks, nr, replace(m, endpoints=(m.handle, m.handle)))], "endpoints")
    x.reject([(x.d.hir, "use", [])], "unresolved source")
    x.change(i, "place", dict(q["place"], projection=[]))
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(a, "op", "Use")
    x.change(a, "type", "bool")
    x.change(a, "auto_ref", not b.events[a]["auto_ref"])
    x.change(move, "copy_type", not b.events[move]["copy_type"])
    x.change(move, "ordinal", 22)
    x.change(move, "move_out", [])
    x.change(move, "place", dict(local=0, projection=[]))
    x.change(result, "callee", "elsewhere")
    block = b.blocks[b.events[move]["at"][0]]
    x.reject([(block["arguments"][b.events[move]["ordinal"] - 1], "span", [1, 2])], "argument span")
    x.reject([(block, "call_source", "OverloadedOperator")], "not a normal call")
    for index in [i, *child[::2]]:
        issue = b.events[index]
        table = b.raw["inferred" if issue["loan"] is None else "indexed"]
        x.reject([(table, str(issue["region"]), "{bb%d[%d]}" % tuple(issue["at"]))],
                 "region misses next use")
    if child:
        j, stage = child
        x.change(j, "place", q["place"])
        if str(q["region"]) in b.raw["inferred"]:
            x.change(j, "region", q["region"])
        x.change(stage, "auto_ref", False)
        x.change(stage, "type", "bool")
    if child or not b.events[a]["auto_ref"]:
        x.reject([(x.d.hir, "address", [])], "missing explicit address")
    return x


path = "aggregate_hold_end_1941"
x = trial(path, 4, 20)
x.wording("*first", "first")
x.wording("read", "write")
x = trial(path, 19, 20)
x.wording("flag is true", "flag is false")
x = trial(path, 21, 13)
x.wording("opaque_reborrow", "other")
x = trial("alias_d_capture", 8, 37)
x.wording("a in longest", "b in longest")
x = trial("field_reborrow_param_1538", 9, 2)
x.wording("r in holder", "s in holder")
x = trial("known_bugs/1823_shared_ref_of_mut_hedge", 11, 15)
x.wording("push", "pop")
x = trial("identity_by_mir_local", 4, 7)
x.wording("2 of replace", "1 of replace")
x = trial("reference_loan_holders_1862", 8, 5)
x.wording("argument 1 of read", "argument 2 of read")
x = trial("mut_ref_passed_as_shared_1329", 15, 3)
x.wording("x in look", "y in look")
x = trial("combos/mut_ref_moves_into_generic_vs_reborrows_concrete", 6, 20)
x.wording("_t in generic", "_v in generic")
x = trial("edition2024/progen_1968_6607_guarded_match_reborrow_release", 7, 40)
x.wording("_t in take_gen", "_u in take_gen")
x = trial("rv3_issues/1695_mut_read_then_oneline_if", 3, 24)
x.wording("else branch", "then arm")
assert not x.b.reasons[5]  # Same-line plain caption also compatible with the second call.
summary()
