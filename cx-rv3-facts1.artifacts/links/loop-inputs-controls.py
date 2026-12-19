"""Only the written move and its private destination share this claim."""
from observe_case import Trial, only, replace, summary
from rv3_link_loop_inputs import call, loop_inputs, sole


def trial(f, owner, key):
    t = Trial(loop_inputs, f, owner, key)
    b = t.b
    (n, a), refs, _ = t.claim
    c = call(b, sole(b, a))
    j = c.args[1]
    u = sole(b, c.result)
    saved = only(b.peers(b.events[u]["at"], "Assignment"))
    assert not any(b.reasons[i] for i in (j, c.result, u, saved))
    ix, = [q[0] for q in refs]
    m = t.d.marks[ix]
    t.detach(0)
    t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
    t.reject([(t.d.marks, ix, replace(m, symbols=("other", "")))], "symbols")
    t.reject([(t.d.tokens, m.handle, set())], "absent tokens")
    t.wording("moved", "copied", 0)
    for style, old, new in [(0, "can’t use", "can use"), (1, "Unusable", "Usable")]:
        words = list(m.words)
        assert old in words[style]
        words[style] = words[style].replace(old, new)
        t.reject([(t.d.marks, ix, replace(m, words=words))], "use after move")
    for fact in ("definition", "use", "cycle"):
        t.reject([(t.d.hir, fact, [])], "absent " + fact)
        t.reject([(t.d.hir, fact, t.d.hir[fact] * 2)], "ambiguous " + fact)
    for i in (n, a, j, u, saved):
        t.change(i, "type", "Other")
        t.change(i, "op", "Cast")
        t.change(i, "place", dict(local=0, projection=[]))
        if i in (n, j, u):
            t.change(i, "copy_type", True)
            t.change(i, "move_out", [])
            t.change(i, "ordinal", 5)
        else:
            t.change(i, "constant", True)
            t.change(i, "unsize_slice", True)
    for i in (n, a, j):
        t.change(i, "repr", dict(b.events[i]["repr"], glue=True))
    for i in (n, a):
        v = b.v[b.events[i]["place"]["local"]]
        t.reject([(v, "copy_type", True)], "copyable")
        t.reject([(v, "ty", "Other")], "local type")
        t.reject([(v, "ref", not v["ref"])], "reference")
    src = b.v[b.events[a]["place"]["local"]]["source"]
    t.reject([(src, "span", [0, 0])], "other private slot")
    t.reject([(c.block, "lang", "IteratorNext")], "other language item")
    t.reject([(c.block["arguments"][0], "span", [0, 0])], "other argument")
    t.change(c.result, "callee", "std::iter::Iterator::next")
    t.change(c.result, "arity", 2)
    t.change(c.result, "type", "Other")


trial("for_over_iterator_var", 3, 25)
trial("for_over_iterator_var", 3, 98)
trial("for_head_moved_1129_1164", 11, 11)
trial("for_head_moved_1129_1164", 12, 2)
trial("for_head_moved_1129_1164", 13, 30)
trial("rv3_v2_iterator_contents", 7, 3)
trial("shapes/v13_s15_deref_coercion_slice_mut", 3, 2)
trial("two_field_borrow_through_ref_1080", 18, 62)
summary()
