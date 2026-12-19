"""Distinguish a loop exit from a call return and possible from definite loans."""
from observe_case import Trial, replace, summary
from rv3_borrows import issue_store
from rv3_calls import call
from rv3_link_branch_ends import decision
from rv3_link_o_joinrows import run
from rv3_link_phases import reservation
from rv3_observe import only, LEND
from rv3_paths import loop_result, outcomes


def probe(name, body, i, n, label, companion=None, bypass=None):
    x = Trial(run, name, body, n)
    b = x.b
    q, e = b.events[i], b.events[n]
    assert q["loan"] == e["loan"]
    assert set(x.claim[0]) == ({n, companion} if companion else {n})
    ref, = x.claim[1]
    pos = ref[0]
    m = b.d.marks[pos]
    x.detach(0)
    for key, val in (("end", m.line+1), ("endpoints", m.endpoints[::-1]), ("role", "line")):
        x.reject([(b.d.marks, pos, replace(m, **{key: val}))], key)
    for old, new in (("possible ", ""), ("of " + label, "of someone_else"), ("mutable", "exclusive")):
        x.wording(old, new, 0)
    for style, prefix in enumerate(("checker stops tracking", "ends")):
        for words in ("", m.words[style].replace(prefix, "continues"), m.words[style] * 2,
                      "On this path, " + m.words[style]):
            pair = list(m.words)
            pair[style] = words
            x.reject([(b.d.marks, pos, replace(m, words=pair))], "occurrence " + str(style))
    if "created for" in m.words[0]:
        x.wording("created for ", "created for another_", 0)
    a = issue_store(b, i)
    wrong = dict(local=0, projection=[])
    x.change(a, "op", "Use")
    x.change(i, "region", 99999)
    x.change(i, "store", wrong)
    x.change(i, "place", wrong)
    x.change(n, "imaginary", True)
    x.change(n, "place", q["store"])
    x.change(n, "successor", [0, 0])
    x.reject([(b.raw["loans"][q["loan"]], "place", wrong)], "lender")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "region gap")
    x.reject([(b.raw, "region_exits", [z for z in b.raw["region_exits"]
                                      if z != [e["successor"], e["loan"]]])], "no exit")
    x.reject([(b.site(i), "span", [0, 1])], "wrong operand")
    x.reject([(b.site(n), "callsite", [0, 1])], "wrong extent")
    k = e["at"][0]
    x.reject([(b.blocks[k], "checked_targets", [])], "missing checked exit")
    for group in ("use", "definition"):
        x.reject([(b.d.hir, group, [])], "missing " + group)
    if bypass is not None:
        bb = b.blocks[bypass]
        live, other = bb["targets"]
        for edge in [live, other]:
            x.reject([(bb, "targets", [edge])], "only one history")
    if companion:
        x.change(companion, "imaginary", True)
        x.change(companion, "successor", [0, 0])
        other = b.events[companion]
        x.reject([(b.raw["loans"][other["loan"]], "place", wrong)], "second loan")
        for style in (0, 1):
            for piece in (0, 1):
                words = list(m.words)
                words[style] = words[style].split(". ")[piece]
                x.reject([(b.d.marks, pos, replace(m, words=words))], "only one clause")
    if b.site(n)["lowering"]:
        x.wording("After the loop", "On each pass", 0)
        x.reject([(b.d.hir, "cycle", [])], "no HIR loop")
        x.reject([(b.site(n), "lowering", [])], "not for")
        case = only(outcomes(b, k))
        read, disc = decision(b, *case[2:4])[1]
        step = loop_result(b, case)
        x.reject([(b.blocks[b.events[step]["at"][0]], "lang", "Other")], "not next")
        x.change(read, "copy_type", False)
        x.change(read, "ordinal", 2)
        x.change(disc, "variants", [])
        x.change(disc, "input", wrong)
        if q["k"] == "Reservation":
            x.change(reservation(b, i).activate, "place", wrong)
        return
    c = call(b, n)
    g = c.args[1]
    a = b.definition(g)
    j = only(b.peers(b.events[a]["at"], LEND))
    x.change(g, "ordinal", 2)
    x.change(c.result, "successor", [0, 0])
    x.change(a, "auto_ref", False)
    x.change(j, "store", wrong)
    x.reject([(c.block, "callee", "other")], "wrong callee")
    x.reject([(b.d.hir, "argument", [])], "no argument")
    x.reject([(b.d.hir, "application", [])], "no HIR application")
    if b.source(a).startswith("loop"):
        x.reject([(b.d.hir, "cycle", [])], "wrong loop")
        x.reject([(b.d.hir, "jump", [])], "missing break")
    else:
        x.reject([(b.d.hir, "leg", [])], "missing match")
    for w in b.defs[b.events[j]["place"]["local"]]:
        x.change(w, "op", "Use")
        x.reject([(b.site(w), "span", [0, 1])], "wrong incoming operand")
    if m.lane:
        x.reject([(b.d.stroke_lanes, m.id, "other")], "wrong stroke")
        read = decision(b, *only(outcomes(b, k))[2:4])[1][0]
        x.change(read, "ordinal", 1)


loops = "shapes/str8_loop_repoint_bottom_read_top"
history = "joined_call_histories_1884"
probe(loops, 5, 3, 30, "a")
probe(loops, 6, 123, 44, "*r", companion=42)
probe(loops, 6, 6, 42, "*r", companion=44)
probe("p4_iterator_review", 23, 7, 65, "a", bypass=0)
probe("fx1_intu10_followups", 25, 49, 44, "n", companion=43)
probe("fx1_intu10_followups", 25, 2, 43, "n", companion=44)
probe(history, 5, 35, 49, "third")
probe(history, 8, 5, 36, "a", bypass=5)
probe("loop_break_call_arg", 3, 26, 38, "*ra")
probe("loop_break_call_arg", 6, 2, 41, "e")
probe("shapes/str8_match_arm_after_continuation", 5, 65, 79, "b")
summary()
