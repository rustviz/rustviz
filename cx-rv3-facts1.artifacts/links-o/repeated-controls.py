"""Each copy of the sentence and each Ref and call are independently necessary."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_borrows import issue_store, loan_key
from rv3_calls import call
from rv3_link_branch_ends import decision
from rv3_link_o_repeated import linear, run
from rv3_paths import outcomes
from rv3_words import clauses


def check(program, owner, first, second, *, ends=False):
    why = "two shared borrow ends at successive calls" if ends else "two shared borrows on one path"
    x = Trial(run, program, owner, first, expect=why)
    b = x.b
    ns, hits, _ = x.claim
    assert ns == (first, second) and len(hits) == 2 and b.reasons[first] == b.reasons[second]
    pos = only({p for p, *_ in hits})
    m = b.by_target[pos].m
    l = m.binding.local
    x.detach(0)
    x.wording("immutable", "mutable", 0)
    for key, val in (("role", "call"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1])):
        x.reject([(x.d.marks, pos, replace(m, **{key: val}))], key)
    for style in (0, 1):
        seq = list(clauses(m.words[style]))
        assert hits[0][1+style][0] != hits[1][1+style][0]
        for _, explain, brief in hits:
            k, size = (explain, brief)[style]
            assert size == 1
            for change in ([], [seq[k]] * 2, ["On this path, " + seq[k]],
                           [seq[k].replace(m.column, "another")]):
                words = list(m.words)
                words[style] = " ".join([*seq[:k], *change, *seq[k+1:]])
                x.reject([(x.d.marks, pos, replace(m, words=words))], "one occurrence " + str(style))
    x.reject([(b.v[l], "guard_ref", True)], "guard")
    x.reject([(x.d.declared, m.handle, [])], "axis declaration")
    x.reject([(x.d.tokens, m.handle, set())], "declaration token")
    for tag in ("definition", "binding"):
        x.reject([(x.d.hir, tag, [])], tag)
    issues = []
    for j in ns:
        e = b.events[j]
        i = only(u for u in b.kind["Borrow"] if loan_key(b.events[u]) == loan_key(e))
        issues.append(i)
        q = b.events[i]
        a = issue_store(b, i)
        assert a is not None
        x.change(i, "kind", "Mut { kind: Default }")
        x.change(i, "store", dict(local=0, projection=[]))
        x.change(i, "region", 999999)
        x.change(a, "op", "Use")
        x.change(a, "type", "&Other")
        x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "different loan place")
        x.reject([(b.raw["indexed"], str(q["region"]), "")], "no region")
        x.reject([(b.site(i), "macros", ["macro"])], "macro source")
        x.reject([(b.blocks[q["at"][0]], "real", False)], "unreachable issue")
        lo, hi = b.site(i)["span"]
        x.reject([(x.d.hir, "use", [u for u in x.d.hir["use"] if not lo <= u[0] < u[1] <= hi])],
                 "missing HIR use")
        if ends:
            c = call(b, j)
            x.change(j, "successor", [0, 0])
            x.change(j, "place", q["store"])
            x.change(j, "imaginary", True)
            x.change(c.result, "callee", "other")
            x.reject([(b.raw, "region_exits", [v for v in b.raw["region_exits"]
                                               if v != [e["successor"], q["loan"]]])], "different exit")
            x.reject([(x.d.hir, "application", [v for v in x.d.hir["application"] if v != c.written])],
                     "missing call")
    u, v = issues
    if not linear(b, u, v):
        u, v = v, u
    assert linear(b, u, v)
    start = b.events[u]["at"][0]
    if b.events[v]["at"][0] != start:
        block = b.blocks[start]
        x.reject([(block, "targets", [*block["targets"], [start, 0]])], "alternative successor")
    x.change(u, "loan", b.events[v]["loan"])
    for branch in outcomes(b, start):
        _, (read, _) = decision(b, *branch[2:4])
        x.change(read, "ordinal", 1)


check("literal_holds_refs_1433", 3, 79, 81)
check("two_refs_tuple", 4, 1, 3)
check("field_lenders_1354", 13, 1, 31)
check("nrfix2_operator_calls", 6, 96, 104)
check("one_line_nested_if_return_1534", 11, 28, 34)
check("repoint_occurrences", 4, 15, 38)
check("repoint_review", 7, 34, 59, ends=True)
check("repoint_review", 9, 29, 73, ends=True)
check("rc_inside", 14, 53, 63, ends=True)
check("combos/closure_captures_ref_to_extended_temporary", 3, 17, 27, ends=True)

folder = base / sys.argv[1]
for program, owner, n in (("one_line_nested_if_return_1534", 11, 16),
                          ("one_line_nested_if_return_1534", 11, 45),
                          ("struct_refilled_partial_drop_1577", 10, 39)):
    d = rb.Drawing(folder, folder / (program + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[n]
d = rb.Drawing(folder, folder / "rv3_1921_drop_holder_overwrite.rs.z")
b = Body(d, d.bodies[10], list(pointer_targets(d)))
run(b)
assert not any(b.reasons[n] for n in (36, 43, 53, 60))
summary()
