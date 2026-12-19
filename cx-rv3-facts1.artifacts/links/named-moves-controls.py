"""Named fields, position-sensitive transfers and moves into a Some arm."""
from observe_case import Trial, only, replace, summary
from rv3_link_named_moves import named_moves, receiver, whole


def trial(name, owner, n, src, dest, *extras):
    t = Trial(named_moves, name, owner, n)
    b = t.b
    move = b.events[n]
    i = only(b.peers(move["at"], "Assignment"))
    j, a = whole(b, n, i)
    assert t.claim[0] == (j, a, n)
    option = receiver(b, i, n)
    shape = b.events[i]["aggregate"]
    for k in (0, 1, 2):
        t.detach(k)
        ix = t.claim[1][k][0]
        m = t.d.marks[ix]
        t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
        if m.lane:
            t.reject([(t.d.marks, ix, replace(m, lane=""))], "missing lane")
        if m.binding:
            key = m.binding
            h = only(h for h, label in t.d.columns.items()
                     if label == m.column.partition(".")[0] and b.binding(m, h) == key)
            t.reject([(t.d.tokens, h, t.d.tokens[h] - {(key.start, key.stop)})], "lost declaration token")
        if k > 0 or not option:
            if option and k == 2 and dest.startswith("field "):
                t.wording("name of the Some payload", "id of the Some payload", k)
            else:
                t.wording(dest, "other.7", k)
    ix = t.claim[1][0][0]
    m = t.d.marks[ix]
    for style, (old, new) in enumerate((("You can’t use", "You can use"), ("Unusable", "Usable"))):
        words = list(m.words)
        assert old in words[style]
        words[style] = words[style].replace(old, new)
        t.reject([(t.d.marks, ix, replace(m, words=words))], "loss in style " + str(style))
    if not option:
        t.wording("value moved from " + src, "copy of another", 2)
    for word, cite in extras:
        t.wording(word, "other", cite)
    for kind in ("use", "definition", "binding", "initializer"):
        t.reject([(t.d.hir, kind, [])], "missing " + kind)
        t.reject([(t.d.hir, kind, t.d.hir[kind] * 2)], "duplicate " + kind)
    for kind in (["argument"] if shape["kind"] == "enum" else ["product_expr", "member_expr"]):
        t.reject([(t.d.hir, kind, [])], "missing " + kind)
        t.reject([(t.d.hir, kind, t.d.hir[kind] * 2)], "duplicate " + kind)
    use = tuple(b.site(j)["span"])
    h = t.d.marks[t.claim[1][0][0]].handle
    t.reject([(t.d.tokens, h, t.d.tokens[h] - {use})], "missing use token")
    for k in (j, n):
        t.change(k, "move_out", [])
        t.change(k, "copy_type", True)
        t.change(k, "place", dict(b.events[k]["place"], projection=[dict(field=0)]))
        t.change(k, "type", "Other")
    t.change(j, "repr", dict(b.events[j]["repr"], glue=not b.events[j]["repr"]["glue"]))
    t.change(a, "op", "Cast")
    t.change(a, "type", "Other")
    t.change(n, "ordinal", shape["arity"])
    t.change(i, "aggregate", dict(shape, constants=[move["ordinal"]]))
    t.change(i, "place", dict(local=0, projection=[]))
    t.change(i, "type", "Other")
    if shape["kind"] == "struct":
        t.change(i, "aggregate", dict(shape, fields=["wrong"]*shape["arity"]))
    if option:
        top, _, _, via = option
        t.change(top, "aggregate", dict(b.events[top]["aggregate"], variant=0))
        if via:
            t.change(via[0], "move_out", [])
            t.change(via[0], "ordinal", 1)
            t.reject([(t.d.hir, "argument", [])], "missing constructor argument")


for idx, src, pos in ((128, "home", "0"), (130, "list", "2"), (131, "a", "3")):
    trial("t2_result_targets", 23, idx, src, "_all." + pos, ("isn’t Copy", 0))
trial("issue_1909_range_init", 3, 5, "s", "tp.0", ("until", 0))
trial("known_bugs/1636_self_struct_update", 9, 22, "p", "outer.pair", ("until", 0))
trial("edition2024/progen_1906_2711_remaining_02", 10, 73, "s", "p.a",
      ("succeeds", 0), ("succeeds", 1), ("succeeds", 2))
trial("edition2024/rv3_1969_00067", 8, 6, "s", "p.b", ("until", 0))
trial("stored_borrow_holder_moved_990", 15, 135, "vb", "h.v", ("vb", 1))
trial("cond_holder_local_ref_1475", 3, 22, "r", "Some payload", ("n > 2", 0), ("L16", 2))
trial("cond_holder_local_ref_1475", 3, 30, "r", "Some payload", ("else", 2))
trial("cond_holder_local_ref_1475", 3, 227, "r", "Some payload", ("other than 0", 0), ("L43", 2))
trial("cond_holder_local_ref_1475", 5, 16, "r", "Some payload", ("L84", 2))
trial("combos/list_node_option_box_drain", 12, 10, "node", "Some payload",
      ("Head arm", 0), ("node", 1), ("L17", 2))
trial("reference_arm_privileges_1962", 3, 28, "child", "Some payload", ("child", 1), ("L18", 2))
trial("struct_literal_moves_1143", 23, 4, "a4", "field name", ("a4", 1), ("1 field", 2))
summary()
