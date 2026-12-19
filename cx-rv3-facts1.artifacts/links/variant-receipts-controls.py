"""Check both cuts of the variant, the payload type, its origin and the actual binding."""
from observe_case import Trial, only, replace, summary
from rv3_link_variant_receipts import selected, variant_receipts


def check(f, o, index, n, form):
    t = Trial(variant_receipts, f, o, index)
    b = t.b
    a = only(b.peers(b.events[n]["at"], "Assignment"))
    q, j, h, k, tag, noun, disc = selected(b, a, n)
    i = q.event
    e = b.events[n]
    for x, (target, *bounds) in enumerate(t.claim[1]):
        m = b.d.marks[target]
        if x == 0 or not any(hit[0] == target for hit in t.claim[1][:x]):
            t.detach(x)
            for prop, v in (("role", "title"), ("symbols", ("other", "")), ("end", m.end + 1)):
                t.reject([(b.d.marks, target, replace(m, **{prop: v}))], prop)
            if m.lane:
                t.reject([(b.d.marks, target, replace(m, lane=""))], "erased path")
            t.reject([(b.d.tokens, m.handle, set())], "missing tokens")
        for style, (start, size) in enumerate(bounds):
            for pos in range(start, start + size):
                cue, text = b.by_target[target].words[style][pos]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Other event.")
                t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
    for key in ("application", "argument", "definition", form):
        t.reject([(b.d.hir, key, [])], key)
    if form == "match":
        t.reject([(b.d.hir, "leg", [])], "no arm")
    t.reject([(b.v[k], "ty", "Other")], "binding type")
    t.reject([(b.v[k], "pattern", dict(b.v[k]["pattern"], span=[1, 3]))], "pattern")
    t.reject([(b.site(a), "callsite", [0, 3])], "callsite")
    t.change(n, "place", dict(local=q.local, projection=[dict(downcast=9), dict(field=0)]))
    t.change(n, "place", dict(local=q.local, projection=[dict(downcast=q.shape["variant"]), dict(field=1)]))
    t.change(n, "fields", ["other"])
    t.change(n, "copy_type", not e["copy_type"])
    t.change(n, "move_out", [] if e["move_out"] else [1])
    t.change(n, "type", "Other")
    t.change(a, "op", "Cast")
    t.change(a, "type", "Other")
    t.change(a, "unsize_slice", True)
    t.change(disc, "input", dict(local=k, projection=[]))
    arm = only(x for x in b.events[disc]["variants"] if x["name"] == tag)
    rest = [x for x in b.events[disc]["variants"] if x != arm]
    for key, value in (("arity", 2), ("index", 9), ("name", "Other"), ("destructor", True)):
        t.change(disc, "variants", [*rest, dict(arm, **{key: value})])
    t.change(disc, "variants", [*rest, arm, arm])
    t.change(i, "aggregate", dict(q.shape, name="Other"))
    t.change(i, "aggregate", dict(q.shape, variant=9))
    t.change(i, "aggregate", dict(q.shape, fields=["other"]))
    t.change(i, "aggregate", dict(q.shape, arity=2))
    t.change(i, "aggregate", dict(q.shape, constants=[0]))
    t.change(i, "type", "Other")
    t.change(j, "ordinal", 1)
    t.change(j, "move_out", [])
    t.change(j, "type", "Other")
    t.change(h, "type", "Other")
    if b.events[h]["k"] == "CallResult":
        t.change(h, "callee", "other")
        t.change(h, "successor", [0, 0])
    else:
        z = only(b.peers(b.events[h]["at"], "Move"))
        t.reject([(b.d.hir, "use", [])], "origin")
        t.change(z, "move_out", [])
        t.change(z, "type", "Other")
        t.change(h, "op", "Cast")
    if index != i and e["copy_type"]:
        assert n not in t.claim[0]
    return t


check("anonymous_copy_source", 3, 3, 10, "match")
check("ctor_scrutinee_807", 10, 0, 8, "match")
check("ctor_scrutinee_807", 14, 3, 24, "match")
check("edition2024/ctor_let_chain_949", 3, 3, 9, "test")
chain = check("edition2024/ctor_let_chain_949", 5, 6, 13, "test")
chain.reject([(chain.d.hir, "operation", [])], "short circuit")
chain.wording("c is true", "c is false", 1)
refs = "iflet_call_value_borrow_row_1548"
check(refs, 5, 12, 20, "test")
check(refs, 5, 147, 148, "test")
check(refs, 6, 25, 31, "test")
check(refs, 7, 29, 36, "test")
check("issue_1909_sibling_move", 3, 27, 28, "initializer").wording("L9", "L7", 0)
check("issue_1909_sibling_move", 4, 21, 28, "initializer")
check("mut_ref_moved_into_result_1128", 11, 14, 14, "test")
check("rv3_m0_value_identity", 11, 22, 22, "match")
check("unbound_temporary", 6, 69, 76, "match")
summary()
