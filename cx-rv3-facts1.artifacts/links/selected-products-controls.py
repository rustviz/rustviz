"""Destroy either whole input, the selected edge, one position, or one branch caption."""
from observe_case import Trial, only, replace, summary
from rv3_link_selected_products import selected_products


def check(f, o, a, reads, whole, guard, token):
    x = Trial(selected_products, f, o, a)
    b = x.b
    seen = set()
    for j, (n, *_) in enumerate(x.claim[1]):
        if n in seen:
            continue
        seen.add(n)
        m = x.d.marks[n]
        x.detach(j)
        x.reject([(x.d.marks, n, replace(m, role="arrow"))], "role")
        x.reject([(x.d.marks, n, replace(m, endpoints=("other", None)))], "endpoint")
        if m.lane:
            x.reject([(x.d.marks, n, replace(m, lane=""))], "lost leg")
    for k in ("use", "leg", "initializer", "definition"):
        x.reject([(x.d.hir, k, [])], "missing " + k)
        x.reject([(x.d.hir, k, x.d.hir[k] * 2)], "second " + k)
    x.wording("When c is true", "When c is false")
    x.wording("moved", "copied", 0)
    x.wording("temporary", "borrowed")
    x.wording(token, "other[2]")
    x.wording("L" + str(guard), "L99")
    x.reject([(b.blocks[0], "tested", dict(local=2, projection=[]))], "wrong tested place")
    h = only(h for h, k in x.d.chosen.items() if k.body == o and k.name == "c")
    x.reject([(x.d.tokens, h, set())], "lost condition token")
    for n in whole:
        x.change(n, "move_out", [])
        x.change(n, "type", "Other")
        x.change(n, "copy_type", True)
        x.change(n, "ordinal", 1)
        x.change(n-1, "unsize_slice", True)
        x.change(n-1, "op", "Ref")
    for n, i in zip(reads, reversed(reads)):
        x.change(n, "place", b.events[i]["place"])
        x.change(n, "type", "Other")
        x.change(n, "fields", ["wrong"])
        x.change(n, "move_out", [])
        x.change(n-1, "place", b.events[i-1]["place"])
    if o == 9:
        for k, val in (("from_end", True), ("min_length", 3)):
            p = b.events[9]["place"]
            info = dict(p["projection"][0]["constant_index"])
            info[k] = val
            x.change(9, "place", dict(p, projection=[dict(constant_index=info)]))
    if o == 3:
        x.reject([(x.d.hir, "member_expr", [])], "lost literal members")
        x.change(25, "aggregate", dict(b.events[25]["aggregate"], constants=[1]))
        x.change(26, "ordinal", 1)
        x.change(27, "copy_type", True)
        x.change(6, "type", "u8")


check("let_tuple_branch_value_1007", 3, 25, [31, 33], [18], 13, "t.1")
check("wt1_destructuring_lets", 8, 6, [11, 13], [7, 9], 24, "p.y")
check("wt1_destructuring_lets", 9, 4, [9, 11], [5, 7], 33, "v[0]")
summary()
