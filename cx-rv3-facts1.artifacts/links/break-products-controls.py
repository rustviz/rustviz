"""Two dots on different rows must still refer to one destructured field."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_break_products import break_products
from rv3_link_destructure import landing


def check(owner, a):
    x = Trial(break_products, "loop_break_destructure_init_1396", owner, a)
    b = x.b
    g = landing(b, a)
    ids, refs, _ = x.claim
    assert ids[-6:] == g.steps
    local = b.events[g.read]["place"]["local"]
    product = only(b.defs[local])
    j = ids[-7]
    for index, (target, *_) in enumerate(refs):
        x.detach(index)
        m = x.d.marks[target]
        for field, value in (("role", "fn"), ("end", 9999), ("endpoints", (None, None))):
            x.reject([(x.d.marks, target, replace(m, **{field: value}))], field)
    name = x.d.marks[refs[-1][0]].column
    x.wording("String", "Vec", len(refs) - 1)
    if len(refs) == 2:
        x.wording(" in a temporary", " without a temporary", 0)
    for field in ("initializer", "definition", "operation", "jump", "cycle", "exits", "use",
                  "product_expr", "member_expr"):
        x.reject([(x.d.hir, field, [])], "HIR " + field)
    jump = only(t for t in x.d.hir["jump"] if t[4] == owner and t[7] == "break"
                and t[0] < b.site(product)["span"][0] < t[1] == b.site(product)["span"][1])
    x.reject([(x.d.hir, "jump", [t[:6] + (t[5], t[7]) if t == jump else t
                                 for t in x.d.hir["jump"]])], "other break target")
    x.reject([(b.v[local]["source"], "span", [0, 1])], "other loop result")
    x.reject([(b.v[b.events[a]["place"]["local"]], "lhs", False)], "hidden binding")
    x.change(product, "place", dict(local=0, projection=[]))
    x.change(product, "op", "Use")
    x.change(j, "ordinal", 99)
    x.change(j, "move_out", [])
    x.change(j, "type", "u32")
    x.change(j, "place", dict(local=0, projection=[]))
    for n in g.steps:
        x.change(n, "type", "u32")
        x.change(n, "place", dict(local=0, projection=[]))
        if b.events[n]["k"] == "Move":
            x.change(n, "move_out", [])
            x.change(n, "ordinal", 1)
    if b.events[ids[0]]["k"] == "CallResult":
        x.change(ids[0], "callee", "other")
        x.change(ids[0], "successor", [0, 0])
        x.reject([(x.d.hir, "application", [])], "missing call")
        fn = b.events[ids[0]]["callee"].split("::")[-1]
        x.wording(fn, "wrong_call", 0)
        x.wording(fn, "wrong_call", 1)
        for style in (0, 1):
            target = refs[-1][0]
            m = x.d.marks[target]
            words = list(m.words)
            words[style] = words[style].replace(name + " receives", "other receives").replace(
                " in " + name + ".", " in other.")
            x.reject([(x.d.marks, target, replace(m, words=words))], "other final recipient")
    else:
        x.change(ids[0], "move_out", [])
        x.change(ids[1], "op", "Ref")
        x.wording("When (i < 3) is false", "When (i < 3) is true", 0)
        x.wording("When (i < 3) is false", "When (i < 3) is true", 2)
    return x


check(4, 4)
check(5, 4)
record = check(9, 4)
record.change(5, "fields", ["n"])
left, right = check(10, 7), check(10, 9)
for x in (left, right):
    first, second = [only(r for r in x.raw["events"] if r == x.b.events[i]) for i in (8, 10)]
    x.reject([(first, "place", second["place"]), (second, "place", first["place"])], "swapped indices")
    x.change(8, "place", dict(local=6, projection=[dict(constant_index=dict(
        offset=0, min_length=1, from_end=False))]))
wild = check(11, 7)
read = only(r for r in wild.raw["events"] if r == wild.b.events[8])
wild.reject([(read, "place", dict(local=4, projection=[dict(field=1)])), (read, "fields", ["1"])],
            "unmoved wildcard")
check(12, 23)
check(13, 4)
check(14, 4)
summary()
