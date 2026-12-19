"""Both histories, the edge, the exact stroke and the named subject are necessary."""
from observe_case import Trial, replace, summary
from rv3_borrows import issue_store
from rv3_link_branch_ends import decision
from rv3_link_o_maybeends import run
from rv3_observe import only


def probe(name, body, n, i, label, holder=None, early=None):
    x = Trial(run, name, body, n, expect="possible loan released on the incoming None edge")
    b = x.b
    q, e = b.events[i], b.events[n]
    assert q["loan"] == e["loan"] and x.claim[0] == (n,)
    t, = x.claim[1]
    m = b.by_target[t[0]].m
    x.detach(0)
    for key, val in (("end", m.line+1), ("endpoints", m.endpoints[::-1]), ("role", "line")):
        x.reject([(b.d.marks, t[0], replace(m, **{key: val}))], key)
    x.reject([(b.d.stroke_lanes, m.id, "other")], "other stroke")
    for old, new in (("possible ", ""), ("None", "Some"), ("of " + label, "of someone_else"),
                     ("mutable", "exclusive"), ("None", "None at runtime")):
        x.wording(old, new, 0)
    if holder:
        x.wording("created for " + holder, "created for a_different_holder", 0)
        x.wording(" created for " + holder, "", 0)
    for style, prefix in enumerate(("the checker stops tracking", "ends")):
        for words in ("", m.words[style].replace(prefix, "continues"), m.words[style] * 2,
                      "On this path, " + m.words[style].split(", ", 1)[1]):
            pair = list(m.words)
            pair[style] = words
            x.reject([(b.d.marks, t[0], replace(m, words=pair))], "occurrence " + str(style))

    wrong = dict(local=0, projection=[])
    a = issue_store(b, i)
    x.change(a, "op", "Use")
    x.change(a, "type", "&Other")
    x.change(i, "store", wrong)
    x.change(i, "kind", "Mut" if q["kind"] == "Shared" else "Shared")
    x.change(i, "region", 99999)
    x.change(n, "imaginary", True)
    x.change(n, "successor", [0, 0])
    x.change(n, "place", q["store"])
    x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "lender")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "region gap")
    x.reject([(b.raw, "region_exits", [z for z in b.raw["region_exits"]
                                      if z != [e["successor"], e["loan"]]])], "no exit")
    k, dest = e["at"][0], e["successor"][0]
    read, d = decision(b, k, dest)[1]
    x.change(read, "copy_type", False)
    x.change(read, "ordinal", 1)
    x.change(read, "place", q["store"])
    x.change(d, "op", "Use")
    x.change(d, "input", q["store"])
    x.change(d, "variants", [])
    x.change(d, "type", "usize")
    bb = b.blocks[k]
    x.reject([(bb, "invalid", [dest])], "unchecked edge")
    x.reject([(bb, "tested", wrong)], "wrong switch")
    x.reject([(bb, "checked_targets", [])], "checked targets")
    x.reject([(b.blocks[dest], "real", False)], "imaginary arm")
    x.reject([(b.site(d), "callsite", [0, 1])], "other discriminant")
    x.reject([(b.site(n), "callsite", [0, 1])], "other selection")
    if early:
        k, live, bypass = early
        assert sorted(b.blocks[k]["targets"]) == sorted([[live, 0], [bypass, 0]])
        x.reject([(b.blocks[k], "targets", [[live, 0]])], "no bypass")
        x.reject([(b.blocks[k], "targets", [[bypass, 0]])], "no issue path")
    for group in ("address", "definition", "use"):
        x.reject([(b.d.hir, group, [])], "no " + group)
    if (b.owner, m.lane) in b.d.legs:
        for group in ("match", "leg", "arm"):
            x.reject([(b.d.hir, group, [])], "no " + group)
    else:
        for group in ("if", "test"):
            x.reject([(b.d.hir, group, [])], "no " + group)


local = "cond_holder_local_ref_1475"
moved = "cond_holder_moved_1464"
probe(local, 3, 34, 16, "s1", "r", (3, 4, 5))
probe(local, 3, 140, 126, "s2", "r")
probe(local, 3, 239, 221, "s2", "r")
probe(local, 4, 29, 18, "s2", "r")
probe(moved, 3, 31, 21, "m2", early=(5, 6, 7))
probe("assign_branch_reborrow_holder_1482", 4, 27, 13, "s2", "r2")
probe("branch_holder_lenders_1404", 9, 238, 222, "m1")
probe("holder_return_clear_of_leg_1476", 6, 99, 6, "a")
probe("ctor_cond_assign_holder_1470", 6, 29, 17, "b")
summary()
