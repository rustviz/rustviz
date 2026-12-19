"""Withhold a yielded component when either its path or a field changes."""
from observe_case import Trial, replace, summary
from rv3_link_destructure import landing
from rv3_link_joins import named
from rv3_link_tuple_paths import fields
from rv3_link_yielded_fields import origin, written, yielded_fields


def trial(f, owner, key, first, top, *, nested=False, replaced=False, condition=None):
    t = Trial(yielded_fields, f, owner, key)
    b = t.b
    g = landing(b, first) if replaced else named(b, first)
    q = written(b, top)
    path = fields(b, q, g.read)
    chain, _, via = origin(b, q, path)
    if key != top:
        assert set((*chain, *g.steps)) == set(t.claim[0])
    else:
        assert t.claim[0] == (top,) and len(t.claim[1]) == 8
        t.wording("second field", "first field")
        t.wording("first field", "second field")
    for j, (ix, *_) in enumerate(t.claim[1]):
        if ix in {h[0] for h in t.claim[1][:j]}:
            continue
        t.detach(j)
        m = t.d.marks[ix]
        t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
        t.reject([(t.d.marks, ix, replace(m, symbols=("other", "")))], "symbols")
        t.reject([(t.d.tokens, m.handle, set())], "lost declaration and use")
        if condition:
            t.wording(condition, "different test", j)
    t.wording("temporary", "return value", 1)
    t.wording("value moved from", "copy of", 2 if replaced else 3)
    t.wording("moved", "copied", 0)
    if replaced:
        t.wording("requires mut on", "needs no mut for", 2)
        t.change(15, "replace", False)
        t.change(15, "drop_live", False)
        t.change(15, "absent", [b.events[15]["place"]])
        t.change(15, "normal", [0, 0])
        t.reject([(t.raw, "runtime", [])], "absent runtime")
    else:
        t.wording("a String", "a Vec", 3)
    labels = ["definition", "use", "initializer", "product_expr", "member_expr"]
    if f.startswith("wt1"):
        labels.append("leg")
    else:
        labels.extend(["cycle", "jump"])
        t.reject([(t.d.hir, "exits", [])], "jump exits another control")
    for fact in labels:
        t.reject([(t.d.hir, fact, [])], "no " + fact)
        t.reject([(t.d.hir, fact, t.d.hir[fact] * 2)], "duplicate " + fact)
    for n in (*chain, *g.steps, *via):
        e = b.events[n]
        t.change(n, "type", "Other")
        t.change(n, "op", "Cast")
        if e.get("aggregate"):
            t.change(n, "aggregate", dict(e["aggregate"], arity=5))
        if e["k"] == "Move":
            t.change(n, "copy_type", True)
            t.change(n, "move_out", [])
            t.change(n, "ordinal", 6)
            t.change(n, "place", dict(e["place"], projection=[dict(field=4)]))
    if nested:
        t.change(g.read, "fields", ["0", "1"])
        t.change(g.read, "place", dict(b.events[g.read]["place"], projection=[dict(field=0)]))
        t.change(19, "place", dict(local=0, projection=[]))


loop = "loop_break_value_receivers"
conditional = "loop_break_value_cond_receivers"
pair = "wt1_destructuring_lets"
old = "destructuring_assign_loop_1253"
trial(loop, 4, 16, 28, 19)
trial(loop, 4, 19, 28, 19)
trial(loop, 4, 30, 30, 19)
trial(conditional, 4, 44, 44, 40, condition="n == 6")
trial(pair, 12, 7, 23, 18, nested=True, condition="c is true")
trial(pair, 12, 28, 27, 18, condition="c is true")
trial(old, 4, 8, 8, 5, replaced=True)
trial(old, 4, 17, 8, 5, replaced=True)
summary()
