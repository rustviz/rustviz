"""The stated loop, earlier None edge and any enclosing branch must all agree."""
from observe_case import Trial, replace, summary
from rv3_borrows import issue_store
from rv3_link_o_loopseries import checked, exhaustion, exit_point, receiver, run


def probe(name, owner, n, i, change, earlier=False, row=None, method=False):
    x = Trial(run, name, owner, n, expect="loan ends on exhaustion of the selected iterator")
    b = x.b
    e, q = b.events[n], b.events[i]
    assert e["loan"] == q["loan"]
    loop = exhaustion(b, n)
    case, j, (_, read, test), cases = exit_point(b, n, loop)
    bb, out = b.blocks[case[2]], b.blocks[case[3]]
    step = b.blocks[b.events[j]["at"][0]]
    t = x.claim[1][0][0]
    m = b.by_target[t].m
    x.detach(0)
    for old, new in (change, (" ends", " starts"), ("borrow of ", "borrow of another ")):
        x.wording(old, new, 0)
    for prop, val in (("lane", m.lane+"0"), ("end", m.end+1), ("endpoints", m.endpoints[::-1]), ("role", "title")):
        x.reject([(x.d.marks, t, replace(m, **{prop: val}))], prop)
    for style in (0, 1):
        for text in ("On this path, " + m.words[style].split(", ", 1)[1], m.words[style] * 2, ""):
            words = list(m.words)
            words[style] = text
            x.reject([(x.d.marks, t, replace(m, words=words))], "heading " + str(style))
    if m.lane:
        x.reject([(x.d.stroke_lanes, m.id, "other")], "misplaced branch")
        x.reject([(x.d.marks, t, replace(m, lane=""))], "outside branch")
    for key in ("cycle", "definition"):
        x.reject([(x.d.hir, key, [])], "missing " + key)
    wrong = dict(local=0, projection=[])
    x.change(n, "place", wrong)
    x.change(n, "successor", out["checked_targets"][1])
    x.change(n, "imaginary", True)
    x.change(i, "region", 999999)
    x.change(i, "store", wrong)
    x.change(issue_store(b, i), "op", "Use")
    x.reject([(b.raw["loans"][e["loan"]], "place", wrong)], "BorrowSet source")
    x.reject([(b.raw, "region_exits", [c for c in b.raw["region_exits"]
                                      if c != [e["successor"], e["loan"]]])], "missing region exit")
    if q["k"] == "Reservation":
        x.reject([(b.raw["loans"][e["loan"]], "activate", e["at"])], "displaced activation")
    x.change(j, "callee", "other")
    x.reject([(step, "lang", "IntoIterator")], "different call")
    x.reject([(step, "checked_targets", [])], "unchecked return")
    x.change(read, "copy_type", False)
    x.change(test, "variants", [])
    x.change(test, "input", wrong)
    x.reject([(bb, "checked_targets", [])], "unchecked decision")
    x.reject([(bb, "switch", [["0", bb["switch"][1][1]], ["1", case[3]]])], "Some edge")
    x.reject([(out, "checked_targets", out["targets"])], "ghost removed")
    x.reject([(out, "targets", out["checked_targets"])], "ghost made real")
    x.reject([(b.blocks[e["successor"][0]], "real", False)], "imaginary successor")
    for pos in (n, j, read, test):
        x.reject([(b.site(pos), "callsite", [0, 1])], "different loop")
    if earlier:
        prior = next(c for c in cases if c != case and c[1] == "None")
        _, old, _, (_, old_read, old_test) = checked(b, prior)
        x.change(old, "callee", "other")
        x.change(old_read, "op", "Return")
        x.change(old_test, "input", wrong)
        x.reject([(b.blocks[prior[2]], "checked_targets", [])], "unchecked first loop")
    if row:
        x.reject([(x.d.physical, row, 999999)], "different numbered row")
    if method:
        res, moved, into = receiver(b, i, loop)
        x.change(res, "callee", "other")
        x.change(moved, "ordinal", 2)
        x.change(into, "callee", "other")
        x.reject([(b.blocks[b.events[into]["at"][0]], "lang", "IteratorNext")], "no IntoIterator")
        x.reject([(b.site(moved), "callsite", [0, 1])], "argument of another loop")
    for typ, _, k, _, _ in cases:
        if typ == "bool" and "iterator ends" in m.words[0]:
            x.reject([(b.blocks[k], "checked_targets", [])], "outer decision")


both = ("both iterators", "either iterator")
single = ("runs out of items", "continues")
probe("borrow_ends_from_facts_review", 4, 111, 73, both, earlier=True)
probe("shared_iter_loop_1081", 10, 239, 189, ("created for q", "created for other"), earlier=True)
probe("call_in_iter_loop", 3, 227, 180, both, earlier=True)
probe("call_in_iter_loop", 3, 350, 309, ("L15", "L19"), row=15)
probe("call_in_iter_loop", 3, 460, 438, ("L19", "L15"), row=19)
probe("edition2024/progen_1906_review_iterator_reborrow", 3, 48, 13, ("true", "false"))
probe("if_branch_nested_decls", 3, 85, 63, ("iterator ends", "iterator starts"))
probe("rv3_iterator_item_1972", 4, 49, 12, ("After the loop", "Before the loop"), method=True)
probe("rv3_iterator_item_1972", 4, 119, 82, single, method=True)
probe("rv3_iterator_item_1972", 4, 254, 223, single, method=True)
summary()
