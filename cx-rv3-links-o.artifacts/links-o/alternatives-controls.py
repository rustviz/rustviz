"""Count possible loans, including indistinguishable ones on a single edge."""
from observe_case import Trial, replace, summary
from rv3_borrows import issue_store
from rv3_link_o_alternatives import run
from rv3_observe import only
from rv3_words import clauses


def trial(name, owner, n, count, peers=0):
    a = Trial(run, name, owner, n, expect="possible loans of one place at a common exit")
    b = a.b
    ends, hits, _ = a.claim
    assert len(ends) == count and len(hits) == 1 + peers
    pos, long, short = hits[0]
    assert long[1] == short[1] == count
    marks = a.d.marks
    m = marks[pos]
    for style in (0, 1):
        seq = list(clauses(m.words[style]))
        for _, left, right in hits:
            start, width = (left, right)[style]
            for k in range(start, start + width):
                for change in ([], [seq[k]] * 2, ["On this path, " + seq[k]]):
                    changed = list(m.words)
                    changed[style] = " ".join([*seq[:k], *change, *seq[k+1:]])
                    a.reject([(marks, pos, replace(m, words=changed))], "copy count or path " + str(style))
    a.detach(0)
    for attr, value in (("role", "line"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1])):
        a.reject([(marks, pos, replace(m, **{attr: value}))], attr)
    a.wording("possible ", "", 0)
    a.wording("mutable borrow", "shared borrow", 0)
    a.wording("borrow of ", "borrow through ", 0)
    e = b.events[n]
    hir = b.d.hir
    for j in b.peers(e["at"], "LoanEnd", e["place"]):
        end = b.events[j]
        if end["successor"] != e["successor"]:
            continue
        i = only(k for k in b.kind["Borrow"] if b.events[k]["loan"] == end["loan"])
        q = b.events[i]
        a.change(j, "place", q["store"])
        a.change(j, "successor", [0, 0])
        a.change(j, "imaginary", True)
        a.change(i, "region", 999999)
        a.change(i, "store", dict(local=0, projection=[]))
        a.change(i, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
        a.change(issue_store(b, i), "op", "Use")
        a.reject([(b.raw["loans"][q["loan"]], "store", q["place"])], "another store")
        a.reject([(b.raw["indexed"], str(q["region"]), "")], "no live history")
        a.reject([(b.raw, "region_exits", [t for t in b.raw["region_exits"]
                                           if t != [end["successor"], end["loan"]]])], "no exported exit")
        x, y = b.site(i)["span"]
        if b.site(i)["macros"]:
            a.reject([(b.site(i), "macros", [])], "other formatter expansion")
        else:
            a.reject([(hir, "address", [h for h in hir["address"] if h[:2] != (x, y)])], "other address")
            a.reject([(hir, "use", [h for h in hir["use"] if not x < h[0] < h[1] <= y])], "other use")
    return a


a = trial("dead_loan_note_sibling_branch_1153", 3, 29, 2)
for b in (2, 3):
    a.reject([(a.b.blocks[1], "targets", [[b, 0]])], "no split")
a = trial("aggregate_operand_loans_1657", 31, 135, 1, 1)
a.reject([(a.b.blocks[1], "targets", [[3, 0]])], "always live")
a.reject([(a.b.blocks[1], "targets", [[2, 0]])], "only bypass")
a.wording("for formatting", "for input", 1)
a = trial("arm_binding_value_1327", 7, 76, 1, 1)
a.wording("created for d2", "created for r2", 1)
trial("arm_binding_value_1327", 9, 93, 2)
trial("borrow_target_types_q_occ", 8, 30, 2).wording("*r", "r", 0)
trial("rv3_1921_drop_holder_overwrite", 10, 175, 4)
trial("known_bugs/1677_drop_holder_rhs", 9, 95, 1, 1)
summary()
