"""Damage each occurrence separately and challenge the histories and uses."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_borrows import issue_store
from rv3_link_o_parallelends import identity, run
from rv3_words import clauses


def check(name, owner, n, mode, count, word):
    x = Trial(run, name, owner, n, expect="common loan exit, " + mode)
    b = x.b
    e = b.events[n]
    ends = [j for j in b.peers(e["at"], "LoanEnd", e["place"])
            if b.events[j]["successor"] == e["successor"]]
    assert len(ends) == count
    targets, hits, _ = x.claim
    assert len(targets) == (1 if mode == prior else count)
    assert len(hits) == count + (mode == prior)
    pos = only({p for p, _, _ in hits})
    t = b.by_target[pos]
    m = t.m
    x.detach(0)
    x.wording("immutable borrow", "mutable borrow", 0)
    x.wording(word, "different", 0)
    for key, val in (("role", "call"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1])):
        x.reject([(x.d.marks, pos, replace(m, **{key: val}))], key)
    for style in (0, 1):
        seq = list(clauses(m.words[style]))
        for _, long, short in hits:
            k, size = (long, short)[style]
            assert size == 1
            for change in ([], [seq[k], seq[k]], ["On this path, " + seq[k]]):
                words = list(m.words)
                words[style] = " ".join([*seq[:k], *change, *seq[k+1:]])
                x.reject([(x.d.marks, pos, replace(m, words=words))], "count or path " + str(style))
    for j in ends:
        kind, _, via = identity(b, j, t)
        i, a = via[:2]
        q = b.events[i]
        assert issue_store(b, i) == a
        x.change(j, "place", q["store"])
        x.change(j, "successor", [0, 0])
        x.change(j, "imaginary", True)
        x.change(i, "kind", "Mut { kind: Default }")
        x.change(i, "store", dict(local=0, projection=[]))
        x.change(i, "region", 999999)
        x.change(a, "op", "Use")
        x.change(a, "type", "&Other")
        x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "wrong loan")
        x.reject([(b.raw["indexed"], str(q["region"]), "")], "not live")
        x.reject([(b.raw, "region_exits", [val for val in b.raw["region_exits"]
                                           if val != [e["successor"], q["loan"]]])], "no exit")
        if kind == "formatter":
            x.reject([(b.site(i), "macros", [])], "formatter expansion")
            x.change(via[2], "ordinal", 99999)
            x.change(via[2], "copy_type", False)
            x.change(via[-1], "successor", [0, 0])
        elif kind == "conversion":
            x.change(via[-1], "callee", "std::ops::DerefMut::deref_mut")
            x.change(via[-2], "ordinal", 0)
        else:
            lo, hi = b.site(i)["span"]
            hir = b.d.hir
            x.reject([(hir, "address", [h for h in hir["address"] if h[:2] != (lo, hi)])], "address")
            x.reject([(hir, "use", [h for h in hir["use"] if not lo < h[0] < h[1] <= hi])], "use")
            if kind == "method":
                x.change(via[-2], "ordinal", 1)
                x.change(via[-2], "copy_type", False)
    return x


prior = "prior loan and formatter"
live = "live and possible loans"
uses = "loans distinguished by use"
check("aggregate_operand_loans_1657", 31, 130, prior, 2, "for formatting ends")
check("holder_moved_into_call_1448", 3, 103, prior, 2, "of v ends")
check("edition2024/progen_1906_1127_01_copied_parameter", 6, 297, prior, 2, "flag is true")
check("holder_tuple_literal_1459", 5, 200, prior, 2, "matches Ok")
check("branch_holder_1435", 13, 88, live, 2, "possible")
check("field_repoint_call_alternatives", 8, 238, live, 3, "possible")
check("iter_mut_holder_1399", 6, 589, live, 4, "for *e6")
check("iter_mut_holder_1399", 4, 247, uses, 2, "for *e2")
check("known_bugs/1823_shared_ref_of_mut_hedge", 11, 413, uses, 2, "for y in choose")
check("lifetime_inside_arg_1084", 15, 90, uses, 2, "used for push")
check("rv3_1969_review", 12, 58, uses, 2, "for s in alternate")
check("macro_format_args_borrow", 5, 54, "separate formatting loans", 2, "for formatting ends")

# The earlier proofs retain groups of solely possible loans, repeated
# identical claims and explicitly distinguished destinations.
folder = base / sys.argv[1]
for p, k, n in (("arm_binding_value_1327", 9, 96), ("borrow_through_aggregate_1340", 52, 455),
                ("return_shared_ref", 6, 113), ("iter_mut_holder_1399", 6, 591)):
    d = rb.Drawing(folder, folder / (p + ".rs.z"))
    b = Body(d, d.bodies[k], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[n]
summary()
