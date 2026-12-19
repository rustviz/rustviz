"""Prove the call without written arguments and the formal it supplies."""
from observe_case import Trial, only, replace, summary
from rv3_link_closure_results import call, closure_results


def check(n):
    t = Trial(closure_results, "known_bugs/1595_struct_arm_parts_moved", 61, n)
    b = t.b
    d = b.d
    i, j = t.claim[0]
    assert len(t.claim[1]) == 2
    inner = call(b, i)
    outer = call(b, j)
    pos = b.events[j]["ordinal"]
    formal = only(raw for raw in d.bodies.values() if raw["name"] == outer.block["callee"])["vars"][pos]
    for index, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(index)
        m = d.marks[target]
        for attr, val in [("role", "title"), ("symbols", ("other", "")), ("end", 8888),
                          ("endpoints", ("other", None))]:
            t.reject([(d.marks, target, replace(m, **{attr: val}))], attr)
        for style in range(2):
            text = list(m.words)
            sent = [cue + w for cue, w in b.by_target[target].words[style]]
            for order in [(0, 2, 1), (2, 0, 1)]:
                text[style] = " ".join(sent[k] for k in order)
                t.reject([(d.marks, target, replace(m, words=list(text)))], "order " + str(style))
        t.wording("to " + formal["names"][0]["name"] + " in", "to other in", index)
        t.wording("in " + outer.target() + ".", "in other.", index)
        t.wording("ends", "starts", index)
    m = b.by_target[t.claim[1][0][0]].m
    fn = only(t for t in b.lines[m.line] if t.m.role == "fn" and t.m.symbols == ("mk", outer.target()))
    g = d.marks[fn.target]
    t.reject([(d.marks, fn.target, replace(g, hit=None))], "invisible consumer")
    t.reject([(d.marks, fn.target, replace(g, symbols=("mk", "other")))], "different consumer")
    for app, tag in [(outer, g.handle), (inner, m.handle)]:
        t.reject([(d.tokens, tag, d.tokens[tag] - {app.written[6:8]})], "code link")
    t.reject([(d.hir, "use", [])], "closure use")
    t.reject([(d.hir, "argument", [])], "actual input")
    t.reject([(formal, "ty", "Other")], "parameter type")
    t.reject([(formal, "arg", False)], "not a parameter")
    t.reject([(formal["names"][0], "place", dict(local=pos + 1, projection=[]))], "different parameter")
    t.change(i, "callable", "FnOnce")
    t.change(i, "successor", [0, 0])
    t.change(i, "type", "Other")
    t.change(j, "ordinal", pos + 1)
    t.change(j, "move_out", [])
    t.change(j, "copy_type", True)
    t.change(j, "type", "Other")
    t.change(outer.result, "callee", "elsewhere")
    receiver = b.definition(inner.args[1])
    empty = b.definition(inner.args[2])
    t.change(receiver, "auto_ref", False)
    t.change(empty, "aggregate", dict(b.events[empty]["aggregate"], arity=1))
    t.change(inner.args[2], "move_out", [])
    end = only(q for q in b.kind["LoanEnd"] if b.events[q]["at"] == b.events[i]["at"]
               and b.events[q]["successor"] == b.events[i]["successor"])
    t.change(end, "successor", [0, 0])
    return t


check(4)
check(41)
check(156)
check(319)
summary()
