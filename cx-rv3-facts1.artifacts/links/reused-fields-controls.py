"""Require the prior value, the replacement edge and both new slots."""
from observe_case import Trial, only, replace, summary
from rv3_link_reused_fields import flow, reused_fields


def exercise(f, o, i, pin):
    x = Trial(reused_fields, f, o, pin)
    b = x.b
    d = b.d
    k, h, values, update, keys, via = flow(b, i)
    assert tuple(keys) == x.claim[0]
    assert len(x.claim[1]) == (4 if len(via) == 2 else 3)
    for ix, (pos, *bounds) in enumerate(x.claim[1]):
        x.detach(ix)
        m = d.marks[pos]
        for attr, val in [("symbols", ("other", "")), ("endpoints", ("other", None)),
                          ("end", 9999), ("role", "title")]:
            x.reject([(d.marks, pos, replace(m, **{attr: val}))], attr)
        for s, (start, size) in enumerate(bounds):
            seq = b.by_target[pos].words[s]
            assert start == 0 and size == len(seq)
            for cue, sentence in seq:
                words = list(m.words)
                words[s] = words[s].replace(cue + sentence, "Other event.")
                x.reject([(d.marks, pos, replace(m, words=words))], "word " + str(s))
            words = list(m.words)
            words[s] = "In the None arm, " + words[s]
            x.reject([(d.marks, pos, replace(m, words=words))], "arm " + str(s))
            if size > 1:
                words = list(m.words)
                first, last = [a + z for a, z in (seq[0], seq[-1])]
                words[s] = words[s].replace(first, "SWAP").replace(last, first).replace("SWAP", last)
                x.reject([(d.marks, pos, replace(m, words=words))], "order " + str(s))
    m = b.by_target[x.claim[1][0][0]].m
    key = m.binding
    x.reject([(d.by_definition, (o, key.start, key.stop), None)], "definition")
    for token in ((key.start, key.stop), h[6:8]):
        x.reject([(d.tokens, m.handle, d.tokens[m.handle] - {token})], "token")
    x.reject([(d.hir, "operation", d.hir["operation"] + [h])], "ambiguous write")
    x.reject([(b.v[k], "product_fields", 3)], "product arity")
    for name in ("operation", "use", "product_expr", "member_expr"):
        x.reject([(d.hir, name, [])], name)
    x.reject([(d.hir, "member_expr", d.hir["member_expr"] * 2)], "ambiguous member")
    agg = b.events[i]["aggregate"]
    for item, value in [("fields", agg["fields"][::-1]), ("kind", "tuple"), ("destructor", True),
                        ("constants", [1]), ("variant", 1), ("arity", 3)]:
        x.reject([(agg, item, value)], item)
    for p, (ids, span, fn) in enumerate(values):
        if span:
            field = agg["fields"][p]
            read = ids[0]
            x.change(read, "fields", ["wrong"])
            x.change(read, "place", dict(local=k, projection=[dict(field=1-p)]))
            link = only(u for u in d.hir["use"] if u[:2] == span and u[4] == o)
            x.reject([(d.hir, "use", d.hir["use"] + [link])], "duplicate input")
            if not update:
                x.reject([(d.hir, "field", [])], "field")
                end = b.site(read)["span"][1]
                mark = only(t.m for t in b.lines[h[2]] if t.m.role == "dot"
                            and t.m.column == key.name + "." + field)
                x.reject([(d.tokens, mark.handle, d.tokens[mark.handle] - {(span[1]+1, end)})], "field token")
                x.reject([(d.tokens, m.handle, d.tokens[m.handle] - {span})], "root token")
        if fn:
            start = ids[0]
            block = b.blocks[b.events[start]["at"][0]]
            x.reject([(block, "call_source", "OverloadedOperator")], "source")
            x.reject([(block, "callee", "other::" + fn)], "callee")
            x.change(start, "successor", [0, 0])
            for name in (["application", "argument", "literal"] if fn == "String::from" else ["application"]):
                x.reject([(d.hir, name, [])], name)
    for j in keys:
        e = b.events[j]
        x.change(j, "type", "Other")
        if e["k"] == "Move":
            x.change(j, "move_out", [])
            x.change(j, "copy_type", True)
            x.change(j, "ordinal", 2)
        if e["k"] == "Assignment":
            x.change(j, "successor", [0, 0])
            x.change(j, "unsize_slice", True)
    d0 = via[0]
    x.change(d0, "absent", [])
    x.change(d0, "initialized", [])
    x.change(d0, "normal", [0, 0])
    x.change(d0, "replace", False)
    x.change(d0, "tracked", False)
    if len(via) == 2:
        run = only(r for r in x.raw["runtime"] if r["at"] == b.events[d0]["at"])
        x.reject([(run, "cleanup", True)], "cleanup")
        x.reject([(run, "place", b.events[d0]["absent"][0])], "drop of moved field")
        x.reject([(run, "fields", ["other"])], "drop field")
        x.reject([(x.raw, "runtime", [])], "absent drop")
        x.reject([(x.raw, "runtime_graph", [])], "drop graph")


a = "self_field_reassign_1411"
b = "struct_reassign_from_self_1508"
exercise(a, 8, 10, 9)
exercise(a, 9, 12, 18)
exercise(b, 10, 19, 18)
exercise(b, 11, 14, 15)
exercise(b, 12, 14, 14)
exercise(b, 12, 29, 36)
exercise(b, 13, 13, 10)
exercise("known_bugs/1636_self_struct_update", 9, 8, 10)
exercise("rv3_issues/1636_struct_update_same_variable", 6, 8, 7)
summary()
