"""Resolve the field, branch, originating token and intervening reborrow."""
from observe_case import Trial, only, replace, summary
from rv3_link_delayed_fields import delayed_fields, field


def check(f, o, n):
    t = Trial(delayed_fields, f, o, n)
    b, d = t.b, t.d
    i, k, j, l, ids, via = field(b, n)
    claims, refs, _ = t.claim
    assert claims == tuple(ids) and not set(via).intersection(ids) and len(refs) == 3
    for r, (pos, *spans) in enumerate(refs):
        t.detach(r)
        m = d.marks[pos]
        for prop, val in [("role", "title"), ("end", 999), ("symbols", ("other", "other"))]:
            t.reject([(d.marks, pos, replace(m, **{prop: val}))], prop)
        if m.lane:
            t.reject([(d.marks, pos, replace(m, lane=""))], "branch removed")
        for style, (start, count) in enumerate(spans):
            for head, text in b.by_target[pos].words[style][start:start+count]:
                words = list(m.words)
                words[style] = words[style].replace(head+text, "Gone.")
                t.reject([(d.marks, pos, replace(m, words=words))], "sentence "+str(style))
                if head:
                    words[style] = m.words[style].replace(head, "If never, ")
                    t.reject([(d.marks, pos, replace(m, words=words))], "branch "+str(style))
    arrow = b.by_target[refs[0][0]].m
    left, right = (b.binding(arrow, h) for h in arrow.endpoints)
    for key in (left, right):
        token = key.start, key.stop
        t.reject([(d.by_definition, (o, *token), None)], "binding")
        t.reject([(d.tokens, h, vs-{token}) for h, vs in d.tokens.items() if token in vs], "definition token")
    h = arrow.endpoints[0]
    t.reject([(d.tokens, h, {s for s in d.tokens[h] if s[1] != b.site(j)["span"][1]})], "use token")
    t.reject([(d.members[right], (0,), "other")], "member")
    for kind in ("initializer", "use", "binding", "definition"):
        t.reject([(d.hir, kind, [])], kind)
    label = only(key for key, row in d.physical.items() if row == d.decls[right][3])
    t.reject([(d.physical, label, 999)], "physical line")
    for r in (1, 2):
        t.wording("once the let ends on L"+str(label), "once the let ends on L"+str(label+1), r)
    q = b.events[n]
    t.change(n, "ordinal", 3)
    t.change(n, "move_out", [])
    t.change(n, "copy_type", not q["copy_type"])
    t.change(n, "type", "Other")
    t.change(i, "aggregate", {**b.events[i]["aggregate"], "fields": ["other"]})
    t.change(i, "aggregate", {**b.events[i]["aggregate"], "variant": 1})
    t.change(i, "aggregate", {**b.events[i]["aggregate"], "arity": 3})
    t.change(i, "unsize_slice", True)
    t.change(i, "successor", [0, 0])
    t.change(i, "type", "Other")
    a = b.definition(n)
    t.change(a, "auto_ref", False)
    t.change(a, "type", "Other")
    t.change(a, "unsize_slice", True)
    t.change(j, "fields", ["wrong"])
    q = b.events[j]
    t.reject([(b.raw["inferred" if q["loan"] is None else "indexed"], str(q["region"]), "{}")], "empty region")
    t.reject([(b.v[l], "guard_ref", True)], "guard view")
    if len(ids) == 2:
        t.change(j, "place", dict(local=l, projection=[]))
        t.change(j, "kind", "Mut { kind: Default }")
        t.reject([(b.v[l], "immutable_ref", False)], "source kind")
    else:
        t.reject([(d.hir, "editable", [])], "mut")
        t.reject([(d.hir, "address", [])], "explicit address")
        t.change(via[1], "auto_ref", False)
        t.change(via[2], "region", b.events[j]["region"])
        t.change(via[2], "place", dict(local=l, projection=[]))


check("assign_branch_struct_fields_1483", 10, 15)
check("assign_branch_struct_fields_1483", 10, 26)
check("branch_holder_lenders_1404", 9, 261)
check("destructure_cond_struct_1471", 12, 16)
check("destructure_cond_struct_1471", 12, 23)
summary()
