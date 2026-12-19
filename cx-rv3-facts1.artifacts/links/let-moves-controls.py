"""Reject a move from a different binding, operand, let or predecessor."""
from observe_case import Trial, only, replace, summary
from rv3_link_let_moves import let_moves


def trial(f, o, i, *, chain=False, again=False, tail=None):
    t = Trial(let_moves, f, o, i)
    b = t.b
    _, n = t.claim[0]
    read = b.events[n]
    x, a, y = (t.d.marks[q[0]] for q in t.claim[1])
    for slot, m in enumerate((x, a, y)):
        p = t.claim[1][slot][0]
        t.detach(slot)
        t.reject([(t.d.marks, p, replace(m, role="call"))], "role")
        t.reject([(t.d.marks, p, replace(m, symbols=("other", "other")))], "symbols")
        if m.lane:
            t.reject([(t.d.marks, p, replace(m, lane=""))], "lane stripped")
        if slot != 1:
            key = b.by_target[p].m.binding
            t.reject([(t.d.tokens, m.handle, t.d.tokens[m.handle] - {(key.start, key.stop)})],
                     "lost binding token")
        t.wording(y.column, "other_binding", slot)
        if chain:
            t.wording("Some", "None", slot)
    use = tuple(b.site(n)["span"])
    t.reject([(t.d.tokens, x.handle, t.d.tokens[x.handle] - {use})], "lost use token")
    for h in ("definition", "binding", "use", "initializer"):
        t.reject([(t.d.hir, h, [])], "missing " + h)
        t.reject([(t.d.hir, h, t.d.hir[h]*2)], "ambiguous " + h)
    for j in (i, n):
        e = b.events[j]
        t.change(j, "type", "Other")
        t.change(j, "op", "Cast")
        t.change(j, "place", dict(e["place"], projection=[dict(field=0)]))
        t.change(j, "repr", dict(e["repr"], glue=not e["repr"]["glue"]))
    t.change(n, "ordinal", 1)
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(i, "place", read["place"])
    t.change(i, "unsize_slice", True)
    if chain:
        for h in ("test", "leg", "operation", "block"):
            t.reject([(t.d.hir, h, [])], "missing " + h)
            t.reject([(t.d.hir, h, t.d.hir[h]*2)], "ambiguous " + h)
        test = only(h for h in t.d.hir["operation"] if h[4] == b.owner
                    and h[10] < use[0] < use[1] < h[11])
        start, end = test[7], test[10]
        src = t.d.source
        t.reject([(vars(t.d), "source", src[:start] + src[start:end].replace(b"&&", b"||") + src[end:])],
                 "different operator")
    if again:
        t.wording("until", "unless", 0)
    if tail:
        t.wording(tail, "L900", 2)
    if b.v[read["place"]["local"]]["ref"]:
        t.wording("mutable reference", "immutable reference", 2)


trial("arrow_heads_1316", 13, 5, tail="L35")
trial("loop_break_join_1296", 6, 9, tail="L51")
for j in (10, 12):
    trial("loop_break_several_values", 3, j, tail="L13")
    trial("loop_break_several_locals", 3, j, tail="L12")
trial("nfix1_mixed_mut_header", 3, 18, tail="L15")
trial("nfix1_mixed_mut_header", 3, 24, again=True, tail="L15")
trial("p4_owner_segments", 8, 18, tail="L22")
trial("rv3_issues/1751_ref_moved_one_arm_read_other", 3, 18, again=True)
for i in (1, 7):
    trial("same_name_plain_owners_share", 13, i)
for o in (4, 5):
    trial("edition2024/chain_block_moves_ref_1262", o, 12, chain=True)
trial("edition2024/chain_multiline_split_1291", 11, 12, chain=True)
trial("edition2024/whole_value_moved_by_chain_953", 4, 153, chain=True)
for i in (6, 37):
    trial("edition2024/shared_name_in_chain_969", 3, i, chain=True)
summary()
