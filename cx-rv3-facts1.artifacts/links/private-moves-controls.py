"""A bare loss is evidence for the one instruction, never for its reader."""
from observe_case import Trial, only, replace, summary
from rv3_link_private_moves import private_moves, sole


def trial(f, owner, n, *, ctor=False, cue=None):
    t = Trial(private_moves, f, owner, n)
    b = t.b
    (read, stage), refs, reason = t.claim
    assert read == n
    j = sole(b, stage)
    p = only(b.peers(b.events[j]["at"], "Assignment"))
    assert not b.reasons[p] and not b.reasons[j]
    ix = refs[0][0]
    m = t.d.marks[ix]
    t.detach(0)
    t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
    t.reject([(t.d.marks, ix, replace(m, symbols=("other", "")))], "symbols")
    t.reject([(t.d.tokens, m.handle, set())], "lost tokens")
    t.wording("moved", "copied")
    t.wording(m.column, "another_binding")
    if len(refs) > 1:
        t.wording("Copy", "Clone")
    if cue:
        t.wording(cue, "a different path")
    for style in (0, 1):
        text = m.words[:]
        text[style] += " The temporary supplies another binding."
        t.reject([(t.d.marks, ix, replace(m, words=text))], "extra delivery")
    for fact in ["definition", "use", *(["application", "argument"] if ctor else ["product_expr", "member_expr"])]:
        t.reject([(t.d.hir, fact, [])], "absent " + fact)
        t.reject([(t.d.hir, fact, t.d.hir[fact] * 2)], "ambiguous " + fact)
    for i in (n, stage, j):
        t.change(i, "op", "Cast")
        t.change(i, "type", "Other")
        t.change(i, "place", dict(local=0, projection=[]))
        t.change(i, "fields", ["other"])
        e = b.events[i]
        t.change(i, "repr", dict(e["repr"], glue=not e["repr"]["glue"]))
        if i != stage:
            t.change(i, "copy_type", True)
            t.change(i, "move_out", [])
            t.change(i, "ordinal", 9)
    for i in (n, stage):
        v = b.v[b.events[i]["place"]["local"]]
        t.reject([(v, "copy_type", True)], "copyable")
        t.reject([(v, "needs_drop", not v["needs_drop"])], "wrong glue")
        t.reject([(v, "ty", "Other")], "local type")
        t.reject([(v, "ref", True)], "reference")
    s = b.v[b.events[stage]["place"]["local"]]["source"]
    t.reject([(s, "span", [0, 0])], "wrong origin")
    t.change(stage, "constant", True)
    t.change(stage, "unsize_slice", True)
    t.change(stage, "successor", [0, 0])
    t.change(p, "aggregate", dict(b.events[p]["aggregate"], arity=7))
    t.change(p, "type", "Other")
    t.change(p, "op", "Use")


literal = "plain_literal_moves_1301"
trial(literal, 7, 2)
trial(literal, 8, 2)
trial(literal, 9, 2)
trial("value_not_resource_1163", 15, 5, ctor=True)
trial("value_not_resource_1163", 17, 6)
trial("struct_literal_moves_1173", 12, 14)
trial("ctor_let_950", 12, 5, ctor=True)
trial("tuple_scrutinee_nested", 3, 8)
trial("enum_payload_destructure_temp", 6, 8, ctor=True)
trial("combos/bst_rotate_reinit_moved_child", 13, 26, ctor=True, cue="matching Node then Some")
summary()
