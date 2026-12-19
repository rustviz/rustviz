"""The payload is extracted only after the correct switch and FalseEdge."""
from observe_case import Trial, replace, summary
from static_cases import runtime_rejected
from rv3_link_o_letbinds import outcomes, run, trace


def probe(name, owner, n, i, form):
    x = Trial(run, name, owner, n, expect="loan ends in successful let-else binding")
    b = x.b
    e = b.events[n]
    k, step = e["at"]
    _, _, orig, yes, test = outcomes(b, k)[-1]
    branch, hop = b.blocks[orig], b.blocks[yes]
    a, = b.peers(b.events[i]["at"], "Assignment")
    f, = (h for h in x.d.hir["failure"] if h[4] == b.owner and h[10] <= b.site(n)["span"][0] < h[11])
    via = trace(b, n, i, a, f, outcomes(b, k))
    assert via[:2] == [i, a] and via[-4] == test
    sw, _, other, write, read = via[-5:]
    t = x.claim[1][0][0]
    m = b.by_target[t].m
    x.detach(0)
    runtime_rejected(x, "When ", "This branch runs because ")
    if len(outcomes(b, k)) == 2:
        x.wording("is_some()", "is_none()", 0)
        x.reject([(x.d.hir, "leg", [])], "outer path")
    for src, dst in (("Some", "None"), ("ends", "starts"), ("immutable", "mutable"),
                     ("borrow of", "borrow of another")):
        x.wording(src, dst, 0)
    for prop, val in (("lane", m.lane[:-1]+"0"), ("lane", ""), ("role", "title"),
                      ("end", m.end+1), ("endpoints", m.endpoints[::-1])):
        x.reject([(x.d.marks, t, replace(m, **{prop: val}))], prop)
    for style in (0, 1):
        for text in ("", m.words[style] * 2, "On this path, " + m.words[style].split(", ", 1)[1]):
            words = list(m.words)
            words[style] = text
            x.reject([(x.d.marks, t, replace(m, words=words))], "style " + str(style))
    x.reject([(x.d.stroke_lanes, m.id, "wrong")], "stroke")
    for key in ("let", "initializer", "failure", "definition", "use", form):
        x.reject([(x.d.hir, key, [])], "missing " + key)
    wrong = dict(local=0, projection=[])
    x.change(i, "region", 999999)
    x.change(i, "store", wrong)
    x.change(a, "op", "Use")
    x.change(n, "place", wrong)
    x.change(n, "successor", [k, step+2])
    x.change(n, "imaginary", True)
    x.reject([(b.raw["loans"][e["loan"]], "place", wrong)], "BorrowSet")
    x.reject([(b.raw, "region_exits", [z for z in b.raw["region_exits"]
                                      if z != [e["successor"], e["loan"]]])], "region exit")
    x.change(test, "input", wrong)
    x.change(test, "variants", [])
    x.change(sw, "copy_type", False)
    x.change(other, "place", wrong)
    x.change(other, "imaginary", True)
    x.change(write, "place", wrong)
    x.change(read, "fields", ["1"])
    x.reject([(b.site(n), "callsite", [0, 1])], "other binding")
    x.reject([(branch, "checked_targets", [[yes, 0]])], "unchecked failure")
    x.reject([(hop, "checked_targets", [[k, 0]])], "missing imaginary alternative")
    x.reject([(hop, "targets", hop["checked_targets"])], "second real edge")
    x.reject([(hop, "real", False)], "imaginary success")
    if form == "application":
        r = via[via.index(sw)-1]
        x.change(r, "callee", "other")
        x.change(via[2], "move_out", False)
        if b.events[r]["callee"].endswith("::first"):
            x.change(via[3], "callee", "other")
            x.change(via[4], "place", wrong)
            x.change(via[5], "op", "Use")


main = "let_else_borrow_end_1408"
probe(main, 3, 13, 4, "address")
probe(main, 7, 22, 4, "address")
probe(main, 8, 30, 10, "application")
probe("let_else_repoint_unused_1579", 4, 13, 2, "application")
probe("edition2024/progen_1906_1127_01_copied_parameter", 6, 192, 113, "application")
# A fixed input does not remove the checked conditional branch.
probe("nested_let_else_1935", 3, 18, 9, "address")
probe("edition2024/progen_1906_1127_01_event_on_dead_column", 3, 21, 12, "address")
summary()
