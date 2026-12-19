"""Require the last field, earlier moves and the exact drop call."""
from observe_case import Trial, replace, summary
from rv3_link_last_fields import call, earlier, last_fields


def trial(f, o, n, cue, fields=2, loop=False):
    t = Trial(last_fields, f, o, n)
    b = t.b
    (read, stage, move), (arrow, part, parent), _ = t.claim
    assert read == n
    l = b.events[n]["place"]["local"]
    assert b.v[l]["product_fields"] == fields
    root = b.by_target[parent[0]]
    h, before = earlier(b, n, root)
    assert len(before) == fields - 1
    for pos, (ix, *_) in enumerate((arrow, part, parent)):
        t.detach(pos)
        m = t.d.marks[ix]
        t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
        t.reject([(t.d.marks, ix, replace(m, symbols=("other", "")))], "symbols")
        t.wording(cue, "some other path", pos)
        if pos < 2:
            t.wording("to drop", "to keep", pos)
            t.wording("move from", "copy from", pos)
            t.wording("from " + b.d.marks[part[0]].column, "from another.field", pos)
        if pos:
            t.reject([(t.d.tokens, m.handle, set())], "no field or use token")
            t.reject([(t.d.marks, ix, replace(m, lane="100001.0"))], "lane")
    t.wording("all fields", "some fields", 2)
    t.reject([(b.v[l], "product_fields", fields + 1)], "missing sibling")
    if fields > 1:
        t.reject([(b.v[l], "product_fields", fields - 1)], "truncated shape")
    t.reject([(b.v[l], "copy_type", True)], "copyable parent")
    for i in [*before, n, move]:
        t.change(i, "copy_type", True)
        t.change(i, "move_out", [])
        t.change(i, "fields", ["sibling"])
        t.change(i, "place", dict(local=l, projection=[dict(field=99)]))
    for i in [n, stage, move]:
        t.change(i, "type", "Other")
        t.change(i, "op", "Cast")
        e = b.events[i]
        t.change(i, "repr", dict(e["repr"], glue=not e["repr"]["glue"]))
    t.change(move, "ordinal", 2)
    t.change(n, "ordinal", 3)
    t.change(stage, "constant", True)
    t.change(stage, "successor", [0, 0])
    t.change(stage, "place", dict(local=0, projection=[]))
    c = call(b, move)
    t.change(c.result, "type", "Other")
    t.change(c.result, "callee", "std::mem::forget")
    t.change(c.result, "arity", 2)
    t.reject([(c.block["arguments"][0], "span", [0, 0])], "other operand")
    facts = ["use", "field", "argument", "application"]
    if loop:
        facts.append("cycle")
    for key in facts:
        t.reject([(t.d.hir, key, [])], "no " + key)
        t.reject([(t.d.hir, key, t.d.hir[key] * 2)], "ambiguous " + key)


pair = "fields_maybe_all_moved_1583"
trial(pair, 8, 9, "c is true")
trial(pair, 8, 17, "c is false and d is true")
trial(pair, 12, 13, "else branch")
trial("remaining_field_reaches_its_arm_move_1966", 6, 18, "flag is true")
trial("struct_last_field_moved_in_arms_1541", 12, 12, "c is true", fields=3)
trial("loop_drop_flags_1026", 8, 28, "n == 0", fields=1, loop=True)
trial("loop_struct_line_1031", 13, 43, "n == 0", loop=True)
summary()
