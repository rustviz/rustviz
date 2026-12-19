"""An imported constructor and a qualified function each need the exact typed input."""
from observe_case import Trial, only, replace, summary
from rv3_calls import call
from rv3_link_call_products import call_products


def check(f, o, n):
    t = Trial(call_products, f, o, n)
    ids, hits, _ = t.claim
    b = t.b
    c = call(b, ids[1])
    target = only(set(hit[0] for hit in hits))
    m = b.d.marks[target]
    t.detach(0)
    t.wording("receives", "loses", 0)
    for key, value in (("end", 9999), ("role", "dot"), ("column", "other"),
                       ("endpoints", ("9", m.endpoints[1])), ("symbols", ("q", m.symbols[1])),
                       ("symbols", (m.symbols[0], "different"))):
        t.reject([(b.d.marks, target, replace(m, **{key: value}))], key)
    t.reject([(b.d.tokens, m.handle, b.d.tokens[m.handle] - {c.written[6:8]})], "call token")
    for key in ("argument", "application"):
        t.reject([(b.d.hir, key, [])], key)
    t.reject([(c.block, "call_source", "OverloadedOperator")], "call source")
    t.change(c.result, "callee", "other")
    t.change(c.result, "arity", 0)
    t.change(c.result, "successor", [0, 0])
    for (i, j), (_, left, right) in zip(zip(ids[::2], ids[1::2]), hits, strict=True):
        w = b.events[i]
        s = w["aggregate"]
        for style, (start, count) in enumerate((left, right)):
            assert count == 1
            cue, body = b.by_target[target].words[style][start]
            for other in ("Other event.", body + " " + body, body.replace(s["name"], "Other")):
                words = list(m.words)
                words[style] = words[style].replace(cue + body, other)
                t.reject([(b.d.marks, target, replace(m, words=words))], "occurrence " + str(style))
        t.reject([(b.site(i), "callsite", [12, 13])], "callsite")
        t.change(j, "ordinal", 0)
        t.change(j, "copy_type", True)
        t.change(j, "move_out", [])
        t.change(j, "type", "Other")
        t.change(i, "type", "Other")
        t.change(i, "op", "Use")
        for prop, value in (("arity", 2), ("variant", 99), ("name", "Other"),
                            ("adt", "Other"), ("fields", ["y"])):
            t.change(i, "aggregate", dict(s, **{prop: value}))
        if s["arity"]:
            t.change(i, "aggregate", dict(s, constants=[]))
            t.reject([(b.d.hir, "literal", [])], "literal")
        if s["kind"] == "enum":
            t.change(i, "aggregate", dict(s, destructor=not s["destructor"]))
            t.reject([(b.d.hir, "case", [])], "case")
            t.reject([(b.d.hir, "case", b.d.hir["case"] * 2)], "duplicate case")
    if len(hits) > 1:
        t.reject([(b.d.hir, "parameter", [])], "parameter")
        t.reject([(b.d.hir, "payload", [])], "payload")
        dst = only(x for x in b.d.bodies.values() if x["name"] == c.block["callee"])
        t.reject([(dst["vars"][2], "ty", "Other")], "parameter type")
        t.wording("as argument 2", "as argument 3", 0)
        t.wording("as argument 3", "as argument 2", 0)
    else:
        j = c.args[1]
        a = b.definition(j)
        t.change(a, "op", "Use")
        t.change(a, "type", "&Other")
        t.change(j, "move_out", [])
        t.change(c.result, "type", "Other")
    return t


alias = "edition2024/assignment_review_p4"
check(alias, 35, 0)
check(alias, 35, 5)
check(alias, 35, 66)
check(alias, 35, 74)
check("combos/assign_drop_vs_mem_replace_drop_point_shift", 10, 15)
check("combos/mem_swap_and_replace_avoid_drop_at_site", 10, 9)
check("combos/panic_between_mem_replace_and_drop_unwinds_both_values", 10, 7)
loop = "combos/list_iterative_drop_mem_replace"
check(loop, 12, 7)
check(loop, 12, 25).wording("On each pass", "On the first pass", 0)
arm = "combos/rc_refcell_list_pop_via_mem_replace"
check(arm, 13, 35)
check(arm, 13, 83).wording("Cons arm", "Nil arm", 0)
summary()
