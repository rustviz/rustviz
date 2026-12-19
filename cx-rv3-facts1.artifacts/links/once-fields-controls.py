"""A field is a distinct place even for a one-member product."""
from observe_case import Trial, only, replace, summary
from rv3_link_once_fields import invocation, once_fields
from rv3_paths import outcomes


def check(f, o, i, index):
    t = Trial(once_fields, f, o, index)
    b, d = t.b, t.d
    ids, refs, _ = t.claim
    j, l, c, sent, (start, pack, arg) = invocation(b, i)
    returning = index == c.result
    assert len(refs) == (6 if returning else 4)
    assert ids == ((index,) if returning else (j, i, sent))
    for h, (pos, *cuts) in enumerate(refs):
        t.detach(h)
        m = d.marks[pos]
        for prop, value in [("end", 999), ("role", "title"), ("symbols", ("bad", "wrong"))]:
            t.reject([(d.marks, pos, replace(m, **{prop: value}))], prop)
        for style, (k, width) in enumerate(cuts):
            for cue, text in b.by_target[pos].words[style][k:k+width]:
                for old in (cue, text):
                    if old:
                        words = list(m.words)
                        words[style] = words[style].replace(old, "Another effect.")
                        t.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
    root, field = (d.marks[pos] for pos, *_ in refs[:2])
    syntax = only(h for h in d.hir["field"] if h[4] == b.owner and h[:2] == c.written[6:8])
    for handle, span in [(root.handle, syntax[6:8]), (root.handle, (root.binding.start, root.binding.stop)),
                         (field.handle, (syntax[7]+1, syntax[1]-1))]:
        t.reject([(d.tokens, handle, d.tokens[handle] - {span})], "token")
    t.reject([(d.members, field.binding, {(0,): "other"})], "member mapping")
    for what in ("use", "field", "application"):
        t.reject([(d.hir, what, [])], what)
    t.change(start, "place", b.events[sent]["place"])
    t.change(j, "fields", ["other"])
    t.change(j, "place", dict(local=l, projection=[dict(field=1)]))
    t.change(j, "move_out", [])
    t.change(j, "copy_type", True)
    t.change(j, "type", "T")
    t.change(i, "op", "Cast")
    t.change(i, "type", "T")
    t.change(sent, "type", "T")
    t.change(sent, "move_out", [])
    t.change(sent, "ordinal", 3)
    t.change(pack, "aggregate", dict(kind="tuple", arity=1, constants=[0]))
    t.change(arg, "ordinal", 3)
    t.change(arg, "move_out", [])
    t.change(c.result, "callable", "Fn")
    t.change(c.result, "callee", "other")
    for path in outcomes(b, b.events[j]["at"][0]):
        t.reject([(b.blocks[path[2]], "switch", [])], "switch")
    if returning:
        m = d.marks[refs[-1][0]]
        t.reject([(d.hir, "initializer", [])], "initializer")
        token = m.binding.start, m.binding.stop
        t.reject([(d.tokens, m.handle, d.tokens[m.handle] - {token})], "destination token")
        t.change(index, "place", b.events[i]["place"])
        t.change(index, "successor", None)
        t.change(index, "type", "Other")


for f, o, i, indexes in [
    ("closure_field_call_once", 6, 6, [7, 9]),
    ("rv3_issues/1704_fnonce_field_and_arg_reassign", 5, 9, [10]),
    ("rv3_issues/1730_fnonce_field_partly_moved", 7, 5, [6, 8]),
]:
    for index in indexes:
        check(f, o, i, index)
summary()
