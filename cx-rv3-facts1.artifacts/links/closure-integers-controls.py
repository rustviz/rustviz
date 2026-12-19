"""Copy through the specified number of dereferences and cast that value."""
from observe_case import Trial, replace, summary
from rv3_link_closure_integers import closure_integers, integer


def check(f, o, n):
    t = Trial(closure_integers, f, o, n)
    b, d = t.b, t.d
    ids, refs, _ = t.claim
    l, label, i, arg, end, exit_, j, k = integer(b, n)
    assert ids == (n, i) and len(refs) == 1
    pos, *cuts = refs[0]
    t.detach(0)
    m = d.marks[pos]
    for attr, val in [("end", 999), ("role", "title"), ("symbols", ("other", "wrong"))]:
        t.reject([(d.marks, pos, replace(m, **{attr: val}))], attr)
    for style, (p, width) in enumerate(cuts):
        for cue, text in b.by_target[pos].words[style][p:p+width]:
            words = list(m.words)
            words[style] = words[style].replace(text, "Something else.")
            t.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
    x, y = b.site(n)["span"]
    key = b.by_target[pos].m.binding
    depth = label.count("*")
    for token in [(key.start, key.stop), (x+depth, y)]:
        t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{token})], "token")
    for name in ("closure", "parameter", "use"):
        t.reject([(d.hir, name, [])], name)
    t.reject([(d.chosen, m.handle, replace(key, body=b.owner))], "owner")
    t.reject([(b.v[l], "immutable_ref", False)], "receiver")
    t.reject([(b.v[l], "ty", "&usize")], "parameter type")
    t.reject([(b.v[l], "arg", False)], "parameter status")
    t.change(n, "place", dict(local=l, projection=["deref"]*(3-depth)))
    t.change(n, "type", "u32")
    t.change(n, "op", "Cast")
    t.change(n, "fields", ["f"])
    t.change(n, "ordinal", 1)
    t.change(n, "copy_type", False)
    t.change(i, "op", "Cast")
    t.change(i, "type", "Other")
    t.change(i, "successor", [0, 0])
    t.change(end, "also_defines", True)
    t.change(exit_, "imaginary", True)
    t.change(exit_, "successor", [0, 0])
    t.change(j, "ordinal", 1)
    t.change(j, "type", "u32")
    t.change(j, "op", "Call")
    t.change(j, "move_out", [])
    t.change(j, "copy_type", False)
    t.change(k, "type", "u32")
    t.change(k, "op", "Use")
    t.change(k, "unsize_slice", True)


for o, n in [(11, 3), (13, 11), (19, 11)]:
    check("boxed_closure_borrow_1104", o, n)
check("boxed_closure_drop_1107", 7, 11)
check("field_value_borrow_find_closure_1100", 11, 3)
check("closure_field_capture_through_ref_1093", 11, 13)
check("rv3_issues/1734_boxed_closure_captures_deref_of_ref", 7, 11)
summary()
