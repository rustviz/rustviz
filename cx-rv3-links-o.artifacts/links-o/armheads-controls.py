"""Distinguish each checked pattern head from its successor and ghost arm."""
from observe_case import Trial, replace, summary
from rv3_borrows import issue_store
from rv3_inventory import loc
from rv3_link_o_armheads import matched, outcomes, run
from rv3_observe import READS, only


def probe(name, owner, n, i, tag, other, holder):
    x = Trial(run, name, owner, n, expect="loan ends between the matched pattern and its arm body")
    b = x.b
    e = b.events[n]
    assert e["loan"] == b.events[i]["loan"]
    t = x.claim[1][0][0]
    m = b.by_target[t].m
    prefix, via = matched(b, n, m)
    assert prefix == "In the " + tag + " arm, "
    (case,) = outcomes(b, e["at"][0])
    _, _, k, d, test = case
    bb, head = b.blocks[k], b.blocks[d]
    read = only(b.peers(bb["end"], READS))
    assert read == via[0]
    x.detach(0)
    for old, new in ((prefix, "In the "+other+" arm, "), (" ends", " starts"), ("borrow of ", "borrow of other ")):
        x.wording(old, new, 0)
    if holder:
        x.wording("created for "+holder, "created for zzz", 0)
    for prop, val in (("lane", ""), ("lane", m.lane.split(".")[0]+".99"), ("end", m.end+1),
                      ("endpoints", m.endpoints[::-1]), ("role", "title")):
        x.reject([(x.d.marks, t, replace(m, **{prop: val}))], prop)
    for style in (0, 1):
        for swap in ("On this path, ", "When Rust gets here, ", ""):
            words = list(m.words)
            words[style] = words[style].replace(prefix, swap)
            x.reject([(x.d.marks, t, replace(m, words=words))], "heading " + str(style))
    x.reject([(x.d.stroke_lanes, m.id, "other")], "wrong stroke")
    for key in ("arm", "match", "leg", "definition"):
        x.reject([(x.d.hir, key, [])], "missing " + key)
    wrong = dict(local=0, projection=[])
    x.change(n, "place", wrong)
    x.change(n, "successor", head["checked_targets"][1])
    x.change(n, "imaginary", True)
    x.change(i, "region", 999999)
    x.change(i, "store", wrong)
    x.change(issue_store(b, i), "op", "Use")
    x.reject([(b.raw["loans"][e["loan"]], "place", wrong)], "BorrowSet source")
    x.reject([(b.raw, "region_exits", [c for c in b.raw["region_exits"]
                                      if c != [e["successor"], e["loan"]]])], "missing region exit")
    x.change(read, "op", "Return")
    x.change(read, "copy_type", False)
    x.reject([(bb, "checked_targets", [])], "unchecked decision")
    x.reject([(bb, "tested", wrong)], "other local")
    x.reject([(bb, "switch", [["99", bb["switch"][0][1]], *bb["switch"][1:]])], "different table")
    x.reject([(bb, "otherwise", d)], "default arm")
    x.reject([(head, "checked_targets", head["targets"])], "ghost removed")
    x.reject([(head, "targets", head["checked_targets"])], "ghost made real")
    x.reject([(head, "checked_targets", [e["successor"], [k, 0]])], "different next arm")
    x.reject([(head, "cleanup", True)], "unwind edge")
    x.reject([(b.site(n), "span", [0, 1]), (b.site(n), "callsite", [0, 1])], "different pattern")
    end = b.sites[loc(e["successor"])]
    x.reject([(end, "span", [0, 1]), (end, "callsite", [0, 1])], "different arm body")
    if test is not None:
        x.change(test, "input", wrong)
        x.change(test, "variants", [])
        x.change(test, "op", "Use")
        x.reject([(bb, "invalid", [])], "unproved fallback")
        if tag == "None":
            x.change(via[2], "kind", "Mut")
            x.reject([(x.d.hir, "address", [])], "source address")
    elif len(via) > 1:
        x.change(via[1], "constant", False)
        x.reject([(x.d.hir, "literal", [])], "no corresponding literal")
        x.reject([(x.d.hir, "initializer", [])], "missing selector definition")
    else:
        x.reject([(b.v[b.events[read]["place"]["local"]], "arg", False)], "no parameter")
    if x.claim[1][0][1][0] == 1:
        peer, last = b.peers(e["at"], "LoanEnd", e["place"])
        assert last == n
        x.change(peer, "imaginary", True)
        x.change(peer, "loan", e["loan"])
        x.change(peer, "successor", head["checked_targets"][1])
        for style in (0, 1):
            words = list(m.words)
            first, sep, second = words[style].partition(". ")
            words[style] = prefix + second[0].lower() + second[1:-1] + sep + "T" + first[len(prefix)+1:] + "."
            x.reject([(x.d.marks, t, replace(m, words=words))], "reversed holders")


probe("borrow_made_in_arm_match", 3, 22, 3, "0", "1", "c")
probe("repoint_match_arms_806", 3, 24, 4, "1", "2", "c")
probe("repoint_match_arms_806", 3, 25, 4, "2", "0", "c")
probe("dead_loan_call_write_1452", 4, 197, 179, "0", "1", "ra")
probe("ref_end_on_other_path_1425", 4, 9, 2, "Some", "None", "x2")
probe("rv3_issues/1865_match_arm_head", 3, 9, 3, "Some", "None", "x")
probe("unused_arm_binding_move_1503", 3, 6, 1, "None", "Some", "")
probe("ref_reassigned_other_ref_dead_1439", 6, 31, 5, "0", "1", "x4")
probe("rv3_issues/1865_match_arm_assignment", 3, 30, 5, "0", "1", "x")
summary()
