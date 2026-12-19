"""Challenge the dispatch and the exact return that retires the loan."""
from observe_case import Trial, replace, summary
from rv3_link_o_implicitreturns import (
    EQ, call, compare, issue_store, only, outcomes, run,
)


def probe(name, owner, n, i, change, fmt=False):
    reason = "end on return from " + ("a formatting write" if fmt else "a string pattern comparison")
    x = Trial(run, name, owner, n, expect=reason)
    b = x.b
    e, q = b.events[n], b.events[i]
    a = issue_store(b, i)
    c = call(b, n)
    assert q["loan"] == e["loan"] and fmt != (c.block["callee"] == EQ)
    t = x.claim[1][0][0]
    m = b.by_target[t].m
    x.detach(0)
    for old, new in (change, (" ends", " starts"), ("borrow of ", "borrow of another ")):
        x.wording(old, new, 0)
    for prop, val in (("end", m.end+1), ("endpoints", m.endpoints[::-1]), ("role", "title")):
        x.reject([(x.d.marks, t, replace(m, **{prop: val}))], prop)
    for style, old in enumerate(("when the call returns", "on return") if fmt
                                else ("when eq returns", "on return from eq")):
        words = list(m.words)
        words[style] = words[style].replace(old, "here")
        x.reject([(x.d.marks, t, replace(m, words=words))], "wrong return")
    for key in ("definition", "use"):
        x.reject([(x.d.hir, key, [])], "missing " + key)
    wrong = dict(local=0, projection=[])
    x.change(i, "region", 999999)
    x.change(i, "store", wrong)
    x.change(a, "op", "Use")
    x.change(n, "place", wrong)
    x.change(n, "imaginary", True)
    x.change(n, "successor", [0, 0])
    x.reject([(b.raw["loans"][q["loan"]], "place", wrong)], "BorrowSet source")
    x.reject([(b.raw, "region_exits", [z for z in b.raw["region_exits"]
                                      if z != [e["successor"], e["loan"]]])], "missing exit")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "missing loan region")
    x.change(c.result, "callee", "other")
    x.change(c.result, "successor", [0, 0])
    x.change(c.result, "type", "Other")
    x.reject([(c.block, "method", False)], "different invocation")
    x.reject([(c.block, "call_source", "Other")], "other lowering")
    x.reject([(c.block, "checked_targets", [])], "unchecked return")
    x.reject([(b.blocks[e["successor"][0]], "real", False)], "imaginary successor")
    if fmt:
        x.reject([(b.site(n), "macros", [])], "lost macro")
        x.reject([(c.block["arguments"][1], "macros", [])], "wrong formatting expansion")
        x.reject([(c.block["arguments"][1], "callsite", [0, 1])], "different macro callsite")
        x.change(c.args[2], "ordinal", 3)
        x.change(b.definition(c.args[2]), "callee", "other")
        if q["k"] == "Reservation":
            active = only(j for j in b.kind["Activation"] if b.events[j]["loan"] == q["loan"])
            x.change(active, "place", wrong)
            x.change(c.args[1], "copy_type", True)
            x.change(a, "auto_ref", False)
            x.reject([(b.raw["loans"][q["loan"]], "activate", q["at"])], "earlier activation")
            x.reject([(c.block["arguments"][0], "span", [0, 1])], "wrong receiver")
        else:
            use = only(j for j in b.users[q["store"]["local"]] if b.events[j]["k"] == "Borrow"
                       and b.site(j)["callsite"] == b.site(n)["callsite"])
            x.change(use, "store", wrong)
            x.change(issue_store(b, use), "op", "Use")
        return
    src, (j, ref, d, read, _, test) = compare(b, c)
    x.change(j, "callee", "other")
    x.change(src.args[1], "ordinal", 2)
    x.change(ref, "store", wrong)
    x.change(d, "op", "Use")
    x.change(read, "copy_type", False)
    x.change(test, "op", "Return")
    x.reject([(b.blocks[e["successor"][0]], "tested", wrong)], "other bool")
    x.reject([(b.blocks[e["successor"][0]], "checked_targets", [])], "unchecked decision")
    x.reject([(b.site(n), "span", [0, 1]), (b.site(n), "callsite", [0, 1])], "other pattern")
    for key in ("arm", "match", "leg", "application"):
        x.reject([(x.d.hir, key, [])], "missing " + key)
    if cases := outcomes(b, e["at"][0]):
        for case in cases:
            x.reject([(b.blocks[case[2]], "checked_targets", [])], "other incoming decision")
        x.wording("comparison is false", "comparison is true", 0)
        for style in (0, 1):
            words = list(m.words)
            words[style] = "On this path, " + words[style].split(", ", 1)[1]
            x.reject([(x.d.marks, t, replace(m, words=words))], "generic branch")
    if m.lane:
        x.reject([(x.d.marks, t, replace(m, lane=""))], "missing lane")
        center = only(dot for node in b.d.panel.iter() if node.get("data-rv-id") == m.id
                      for dot in node.iter() if dot.get("cx") and dot.get("cy"))
        assert center is not None
        x.reject([(center.attrib, "cx", "-1")], "different connector")
        x.reject([(center.attrib, "cy", "-1")], "different stroke endpoint")


probe("crfix2_strlit_arm", 4, 12, 1, ("eq", "ne"))
probe("known_bugs/1578_match_scrutinee_ref_repointed", 3, 22, 2, ("mutable", "immutable"))
probe("known_bugs/1578_match_scrutinee_ref_repointed", 4, 19, 2, ("created for r", "created for q"))
probe("known_bugs/1578_match_scrutinee_ref_repointed", 6, 43, 4, ("eq", "ne"))
probe("edition2024/progen_1906_1127_46_invalid_state", 6, 128, 94, ("matching Some", "matching None"))
probe("edition2024/rv3_1969_00283", 15, 175, 148, ("flag is true", "flag is false"))
probe("known_bugs/1686_match_unused_ref", 3, 20, 8, ("*b", "b"))
probe("derive_debug", 7, 69, 3, ("*out", "out"), True)
probe("fmt_macro_args_824", 4, 348, 304, ("mutable", "immutable"), True)
probe("fmt_macro_args_824", 4, 407, 5, ("created for r2", "created for other"), True)
probe("fmt_macro_args_824", 4, 408, 362, ("out", "other"), True)
summary()
