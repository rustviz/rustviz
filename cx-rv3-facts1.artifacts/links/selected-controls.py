"""Replay all legs separately, including a move back into its source."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_selected import assignments, joined


def trial(name, owner, put):
    x = Trial(assignments, name, owner, put)
    b = x.b
    ids, refs, _ = x.claim
    j, legs = joined(b, put)
    assert ids[-2:] == (j, put) and len(legs) >= 2
    seen = set()
    for index, (t, *spans) in enumerate(refs):
        m = x.d.marks[t]
        if t not in seen:
            x.detach(index)
            for key, change in [("endpoints", (None, None)), ("end", m.end + 1), ("role", "line")]:
                x.reject([(x.d.marks, t, replace(m, **{key: change}))], key)
            seen.add(t)
        # Removing either half of a loss or changing only one leg of a
        # shared receipt must revoke the complete assignment.
        for style, (start, size) in enumerate(spans):
            for q in range(start, start + size):
                cue, body = b.by_target[t].words[style][q]
                words = list(m.words)
                words[style] = words[style].replace(cue + body, "Unrelated event.")
                x.reject([(x.d.marks, t, replace(m, words=words))], "wording " + str(style))
    for key in ("leg", "operation", "use"):
        x.reject([(x.d.hir, key, [])], "missing " + key)
    l = b.events[j]["place"]["local"]
    x.reject([(b.v[l]["source"], "span", [0, 1])], "another result slot")
    for leg in legs:
        block = b.blocks[b.events[leg[0]]["at"][0]]
        x.reject([(block, "targets", block["targets"] + [[0, 0]])], "alternate normal path")
    for n in ids:
        e = b.events[n]
        x.change(n, "place", dict(local=0, projection=[]))
        x.change(n, "type", "bool")
        if e["k"] == "Move":
            x.change(n, "move_out", [])
            x.change(n, "ordinal", 1)
            x.change(n, "copy_type", True)
        elif e["k"] == "CallResult":
            x.change(n, "callee", "different_builder")
            x.change(n, "successor", [0, 0])
            x.change(n, "arity", 2)
        else:
            x.change(n, "op", "Cast")
            x.change(n, "constant", True)
    return x


initial = "assign_branch_value_1006"
a = trial(initial, 3, 11)
a.wording("When c is true", "When c is false", 2)
a.wording("else branch", "then branch", 4)
a.wording("value moved from f", "value moved from g", 1)
a.wording("value moved from g", "value moved from f", 5)
a.reject([(a.b.blocks[0], "targets", a.b.blocks[0]["targets"] + [[3, 0]])], "bypass both writers")
a = trial(initial, 4, 9)
a.wording("other than 0", "other than 1", 0)
a.wording("0 arm", "1 arm", 5)
trial(initial, 5, 15)
for owner, put in [(3, 12), (5, 16), (7, 11)]:
    trial("reassign_branch_value_1010", owner, put)
for owner in (9, 11):
    trial("one_line_arm_overlap_1264", owner, 54)
for owner, put in [(11, 24), (12, 18)]:
    trial("edition2024/assignment_review_p4", owner, put)
v = trial("assign_branch_holder_1455", 3, 220)
v.wording("result of vec!", "result of drop", 0)
v.wording("When c is true", "When c is false", 0)
for owner, put in [(3, 85), (5, 72)]:
    trial("assign_branch_reborrow_holder_1482", owner, put)
for put in (122, 298):
    trial("assign_branch_vec_holder_1477", 3, put)
summary()
