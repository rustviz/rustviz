"""Break the constructor, captured slot, use, receiver, branch or parent dot."""
from observe_case import Body, Trial, only, replace, summary
from rv3_link_enclosed_lengths import attest, constructor, enclosed_lengths


def check(f, o, n, outside=None):
    t = Trial(enclosed_lengths, f, o, n)
    d = t.d
    if outside:
        a, b = t.b, Body(d, d.bodies[outside], t.b.target)
    else:
        b = t.b
        a = Body(d, d.bodies[b.owner], b.target)
    form, built = constructor(b, a)
    field, c, ids, hit = only(attest(b, a, outer=bool(outside)))
    j, w, mv, end = ids
    key = field.binding
    assert t.claim[0] == ((field.operand,) if outside else (w, mv))
    pos = hit[0]
    m = d.marks[pos]
    t.detach(0)
    if outside:
        t.wording("moved", "returned")
        for style, word in enumerate(("You can’t use", "Unusable")):
            words = list(m.words)
            words[style] = words[style].replace(word, "Other")
            t.reject([(d.marks, pos, replace(m, words=words))], "loss "+str(style))
    else:
        t.wording("Inside the closure", "Before the closure")
        t.wording("captured", "original")
        t.wording("len", "capacity")
        t.wording("ends", "continues")
    t.reject([(d.marks, pos, replace(m, role="call"))], "role")
    t.reject([(d.marks, pos, replace(m, symbols=("other", "")))], "symbol")
    t.reject([(d.marks, pos, replace(m, endpoints=(None, m.handle)))], "endpoints")
    for token in ((key.start, key.stop), tuple(b.site(j)["span"])):
        t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{token})], "definition or use")
    for h in ("body", "closure", "use", "application", "argument"):
        t.reject([(d.hir, h, [])], h)
        t.reject([(d.hir, h, d.hir[h]*2)], "duplicate "+h)
    debug = only(z for z in b.v[1]["names"] if z["place"] == field.place)
    t.reject([(debug, "name", "other")], "debug name")
    t.reject([(debug["place"], "projection", [dict(field=91)])], "debug path")
    t.reject([(b.v[1], "ty", "&Other")], "closure receiver")
    t.reject([(b.raw["source"], "span", [1, 2])], "closure header")

    def change(body, i, prop, val):
        item = only(raw for raw in body.raw["events"] if raw == body.events[i])
        t.reject([(item, prop, val)], prop)

    ctor = only(raw for raw in a.raw["events"] if raw == a.events[field.creation])
    agg = ctor["aggregate"]
    t.reject([(agg, "owner", 9999)], "closure identity")
    t.reject([(agg, "arity", agg["arity"]+1)], "arity")
    change(a, field.creation, "type", "Other")
    change(a, field.operand, "ordinal", 99)
    change(a, field.operand, "type", "Other")
    change(a, field.operand, "move_out", [])
    change(b, j, "place", dict(local=1, projection=[dict(field=90)]))
    change(b, j, "kind", "Mut { kind: Default }")
    change(b, w, "auto_ref", False)
    change(b, mv, "move_out", [])
    change(b, mv, "copy_type", False)
    change(b, mv, "ordinal", 2)
    change(b, c.result, "type", "Other")
    change(b, c.result, "successor", [0, 0])
    change(b, c.result, "callee", "other")
    if form == "tail":
        t.reject([(b.v[2], "ty", "Other")], "signature input")
        t.reject([(b.v[0], "ty", "Other")], "signature result")
        t.reject([(a.v[0], "ty", "Other")], "constructor result")
    else:
        stage = a.definition(field.operand)
        loan = only(a.peers(a.events[stage]["at"], "Borrow"))
        change(a, stage, "type", "Other")
        change(a, loan, "place", dict(local=key.local, projection=[dict(field=50)]))


check("closure_field_call", 8, 2, 10)
check("closure_field_call", 10, 8)
check("closure_return_move", 3, 2, 5)
check("closure_return_move", 5, 8)
check("closure_return_move", 6, 4, 8)
check("closure_return_move", 8, 21)
check("combos/closure_arg_evaluated_before_two_phase_activation", 4, 7)
check("combos/closure_created_inside_let_chain_borrows_first_binding", 4, 6)
check("loan_returned_in_one_arm_1417", 4, 7)
check("unreachable_return_after_break_1935", 7, 7)
summary()
