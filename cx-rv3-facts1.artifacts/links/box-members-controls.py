"""MIR field, source syntax, exact owner, sibling state and receiver of a partial move."""
from observe_case import Trial, only, replace, summary
from rv3_link_box_members import box_members, origin
from rv3_transfers import transfers


def read(b):
    transfers(b)
    box_members(b)


def check(f, o, n, syntax=None):
    t = Trial(read, f, o, n)
    b = t.b
    i = only(b.peers(b.events[n]["at"], "Assignment"))
    q, l, k, field, rest, (d, j, a, z) = origin(b, i)
    assert q == n
    for ix, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(ix)
        m = b.by_target[target].m
        for prop, v in (("role", "title"), ("symbols", ("other", "")), ("end", m.end + 1)):
            t.reject([(b.d.marks, target, replace(m, **{prop: v}))], prop)
        if m.lane:
            t.reject([(b.d.marks, target, replace(m, lane=""))], "erased path")
        for style, (start, size) in enumerate(bounds):
            for pos in range(start, start + size):
                cue, text = b.by_target[target].words[style][pos]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Other event.")
                t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
    for key in ("definition", "use", "member_expr", "product_expr", "application"):
        t.reject([(b.d.hir, key, [])], key)
    if b.source(n).endswith("." + field):
        t.reject([(b.d.hir, "field", [])], "field access")
    if syntax:
        t.reject([(b.d.hir, syntax, [])], syntax)
    if syntax == "match":
        t.reject([(b.d.hir, "leg", [])], "missing match arm")
    elif syntax == "test":
        t.reject([(b.d.hir, "test", b.d.hir["test"] * 2)], "ambiguous test")
    src = b.by_target[t.claim[1][2][0]].m
    loc = (src.binding.start, src.binding.stop)
    t.reject([(b.d.tokens, src.handle, {loc})], "missing use token")
    t.reject([(b.d.tokens, src.handle, b.d.tokens[src.handle] - {loc})], "missing owner token")
    t.reject([(b.v[l], "ty", "std::boxed::Box<Other>")], "payload type")
    t.reject([(b.site(n), "callsite", [9, 11])], "callsite")
    t.change(n, "place", dict(local=l, projection=["deref", {"field": 99}]))
    t.change(n, "place", dict(local=l, projection=[{"field": 0}]))
    t.change(n, "fields", ["other"])
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(i, "type", "Other")
    t.change(i, "unsize_slice", True)
    t.change(i, "op", "Cast")
    t.change(d, "callee", "Other::new")
    t.change(d, "successor", [0, 0])
    t.change(j, "ordinal", 2)
    t.change(j, "move_out", [])
    shape = b.events[a]["aggregate"]
    t.change(a, "aggregate", dict(shape, arity=shape["arity"] + 1))
    if shape["kind"] == "struct":
        t.change(a, "aggregate", dict(shape, fields=["other" if s == field else s for s in shape["fields"]]))
    t.change(z, "ordinal", 999)
    t.change(z, "move_out", [])
    t.change(z, "type", "Other")
    if not b.root(k):
        h = t.claim[0][2]
        t.change(h, "ordinal", 2)
        t.change(h, "move_out", [])
    return t


check("box_field_move", 8, 10).wording("b.age", "b.name", 2)
check("box_field_move_all", 6, 7)
check("box_field_move_branch", 7, 14).wording("c is true", "c is false", 1)
check("box_partial_move_890", 12, 131, "initializer")
check("box_partial_move_890", 12, 7, "initializer")
pat = "box_partial_move_match_892"
check(pat, 6, 7, "test")
check(pat, 6, 338, "test")
check(pat, 6, 83, "match")
check(pat, 6, 281, "match")
check("box_payload_reassign_893", 7, 166, "initializer")
check("box_payload_reassign_893", 7, 246, "initializer")
check("box_payload_whole_move_898", 4, 300, "initializer").wording("k == 1", "k == 0", 0)
check("edition2024/assignment_replacements_p4", 15, 21)
check("shapes/cr_p11c_rec_move_field", 5, 7, "initializer")
summary()
