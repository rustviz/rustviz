"""Prove the operator and every incoming operand, including repeated copies."""
from observe_case import Trial, only, replace, summary
from rv3_link_operator_inputs import operands, operator_inputs


def check(f, o, i, k):
    t = Trial(operator_inputs, f, o, i)
    b, d = t.b, t.d
    c, l, ids, via, symbol = operands(b, k)
    claims, refs, _ = t.claim
    assert claims == tuple(ids) and k not in claims and len(refs) == 1+len(c.args)
    for r, (pos, *spans) in enumerate(refs):
        t.detach(r)
        m = d.marks[pos]
        for name, val in [("role", "title"), ("end", 999), ("symbols", ("other", "other"))]:
            t.reject([(d.marks, pos, replace(m, **{name: val}))], name)
        for style, seq in enumerate(b.by_target[pos].words):
            for head, text in seq:
                words = list(m.words)
                words[style] = words[style].replace(head+text, "Some other action.")
                t.reject([(d.marks, pos, replace(m, words=words))], "sentence " + str(style))
    m = b.by_target[refs[0][0]].m
    key = m.binding
    token = key.start, key.stop
    t.reject([(d.by_definition, (o, *token), None)], "binding")
    t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{token})], "declaration token")
    t.reject([(d.hir, "use", [])], "source use")
    t.reject([(c.block, "call_source", "Normal")], "call source")
    t.reject([(c.block, "method", False)], "method")
    t.reject([(c.block, "cleanup", True)], "cleanup")
    t.reject([(c.block, "callee", "other")], "callee")
    t.change(k, "callee", "other")
    t.change(k, "arity", 8)
    t.change(k, "successor", [0, 0])
    t.change(k, "unsize_slice", True)
    for a in range(0, len(ids), 3):
        n, w, j = ids[a:a+3]
        t.change(n, "ordinal", 1)
        t.change(n, "fields", ["wrong"])
        t.change(n, "copy_type", not b.v[l]["copy_type"])
        t.change(n, "move_out", [999] if b.v[l]["copy_type"] else [])
        t.change(n, "type", "Other")
        t.change(w, "type", "Other")
        t.change(w, "successor", [0, 0])
        t.change(w, "unsize_slice", True)
        t.change(w, "op", "Cast")
        t.change(j, "ordinal", 7)
        t.change(j, "copy_type", not b.v[l]["copy_type"])
        t.change(j, "type", "Other")
        t.change(j, "move_out", [])
        t.reject([(c.block["arguments"][a//3], "span", [0, 1])], "operand")
    if symbol == "-":
        op = tuple(c.site["span"])
    else:
        t.reject([(d.hir, "operation", [])], "operation")
        pos, other = refs[1][0], refs[2][0]
        t.reject([(d.marks, pos, replace(d.marks[pos], hit=d.marks[other].hit))], "single hit")
        for u in (ids[0], ids[3]):
            t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{tuple(b.site(u)["span"])})], "operand token")
        op = only((x, z) for vals in d.tokens.values() for x, z in vals
                  if b.site(ids[0])["span"][1] <= x < z <= b.site(ids[3])["span"][0])
        left, right = (only(q for q in t.raw["events"] if q == b.events[j]) for j in (ids[2], ids[5]))
        t.reject([(left, "ordinal", 2), (right, "ordinal", 1)], "exchanged inputs")
    h = only(h for h, vals in d.tokens.items() if op in vals)
    t.reject([(d.tokens, h, d.tokens[h]-{op})], "operator token")
    if b.v[l]["arg"]:
        t.reject([(d.hir, "parameter", [])], "parameter")
        t.change(via[-2], "also_defines", True)
        t.change(via[-1], "imaginary", True)
        t.change(via[-1], "successor", [0, 0])
        t.change(k, "type", "u32")
        if o != b.owner:
            t.reject([(d.hir, "closure", [])], "closure")
    else:
        for label in ("definition", "editable"):
            t.reject([(d.hir, label, [])], label)
        t.reject([(b.v[l], "needs_drop", False)], "type")


check("operator_result_destination_1351", 21, 34, 35)
check("operator_result_struct_fields", 16, 3, 6)
check("operator_result_struct_fields", 17, 67, 69)
check("unary_operand_copies", 7, 7, 6)
check("unary_operand_copies", 11, 52, 51)
check("testBorrow", 3, 2, 7)
check("testBorrow", 3, 9, 7)
summary()
