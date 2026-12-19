"""Changing any writer, slot, formal or the order should withdraw the group."""
from observe_case import Trial, only, replace, summary
from rv3_link_result_inputs import argument, product, result_inputs
from rv3_calls import call


def check(f, o, i, pin):
    trial = Trial(result_inputs, f, o, pin)
    b = trial.b
    d = b.d
    s = product(b, i)
    c, j = argument(b, i)
    if s["kind"] != "enum":
        outer, moved = argument(b, c.result)
    else:
        outer, moved = c, j
    pos, *bounds = only(trial.claim[1])
    m = d.marks[pos]
    trial.detach(0)
    for key, val in [("end", 9999), ("role", "title"), ("symbols", ("other", "")),
                     ("handle", "absent"), ("endpoints", ("absent", None))]:
        trial.reject([(d.marks, pos, replace(m, **{key: val}))], key)
    trial.reject([(d.tokens, m.handle, d.tokens[m.handle] - {outer.written[6:8]})], "function token")
    for style, (start, size) in enumerate(bounds):
        seq = b.by_target[pos].words[style]
        assert start == 0 and size == len(seq)
        for cue, sentence in seq:
            words = list(m.words)
            words[style] = words[style].replace(sentence, "Different input.")
            trial.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
            words[style] = "When ready, " + m.words[style]
            trial.reject([(d.marks, pos, replace(m, words=words))], "path " + str(style))
        if len(seq) > 1:
            words = list(m.words)
            words[style] = " ".join(t for _, t in seq[::-1])
            trial.reject([(d.marks, pos, replace(m, words=words))], "order " + str(style))
    for key in ("application", "argument"):
        trial.reject([(d.hir, key, [])], key)
        trial.reject([(d.hir, key, d.hir[key] * 2)], "duplicate " + key)
    if s["kind"] != "enum":
        for key in ("product_expr", "member_expr", "parameter"):
            trial.reject([(d.hir, key, [])], key)
        trial.reject([(d.hir, "member_expr", d.hir["member_expr"] * 2)], "two slots")
        formal = only(q for q in d.bodies.values() if q["name"] == outer.block["callee"])["vars"][1]
        trial.reject([(formal, "ty", "Other")], "formal type")
        trial.reject([(formal["names"][0], "name", "other")], "parameter name")
    elif s["arity"] == 2 or s["adt"] == "ControlFlow":
        trial.reject([(d.hir, "case", [])], "variant")
        trial.reject([(d.hir, "payload", [])], "payload")
        if s["arity"] == 2:
            trial.reject([(d.hir, "literal", [])], "literal")
    for z in dict.fromkeys([outer.result, c.result]):
        app = call(b, z)
        trial.reject([(app.block, "callee", "other_function")], "callee")
        trial.reject([(app.block, "call_source", "OverloadedOperator")], "method")
        trial.reject([(app.block["arguments"][0], "span", [0, 1])], "argument span")
    for q in dict.fromkeys([*trial.claim[0], j, moved, i]):
        e = b.events[q]
        trial.change(q, "type", "Other")
        if e["k"] == "Move":
            trial.change(q, "copy_type", True)
            trial.change(q, "move_out", [])
            trial.change(q, "ordinal", 10)
            trial.change(q, "place", dict(e["place"], projection=[dict(field=0)]))
        if e["k"] == "Assignment":
            agg = e["aggregate"]
            trial.reject([(agg, "arity", 99)], "arity")
            trial.reject([(agg, "constants", [99])], "constant slot")
            if agg["kind"] in ("enum", "struct"):
                trial.reject([(agg, "variant", 99)], "variant index")
                trial.reject([(agg, "fields", ["other"])], "field identity")
            trial.change(q, "unsize_slice", True)
            trial.change(q, "successor", [0, 0])
        if e["k"] == "CallResult":
            leaf = call(b, q)
            trial.reject([(leaf.block, "callee", "different_function")], "source call")
            trial.reject([(leaf.block, "call_source", "OverloadedOperator")], "source kind")


a = "fx1_intu10_followups"
check(a, 30, 12, 20)
check(a, 30, 31, 25)
check(a, 30, 48, 45)
check("rv3_facts_review_1850", 23, 15, 13)
check("combos/enum_guard_before_range_arm", 11, 1, 5)
check("combos/refcell_option_box_take_avoids_double_borrow", 5, 3, 3)
check("control_flow_try_1607", 6, 1, 2)
check("rv3_issues/1639_try_box_deref", 3, 1, 0)
summary()
