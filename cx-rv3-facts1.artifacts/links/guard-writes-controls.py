"""Guard return, direct assignment or drop and replacement, and visible source."""
from observe_case import Trial, replace, summary
from rv3_link_guard_writes import checked, guard, guard_writes, short, source


def check(f, owner, g):
    t = Trial(guard_writes, f, owner, g)
    b, d = t.b, t.d
    c, fn, kind, payload, inputs = guard(b, g)
    i, end, until, parts = short(b, c, kind, payload)
    a, n, out, *stores = parts
    assert t.claim[0][:4] == (g, a, n, out)
    assert (len(stores) == 2) == (len(t.claim[0]) == 6)
    for j, (pos, *spans) in enumerate(t.claim[1]):
        t.detach(j)
        m = d.marks[pos]
        t.reject([(d.marks, pos, replace(m, role="title"))], "role")
        t.reject([(d.marks, pos, replace(m, end=9999))], "extent")
        for style, (k, size) in enumerate(spans):
            for head, word in b.by_target[pos].words[style][k:k+size]:
                for label, new in [("words", "Unrelated."), ("branch", "On this path, "+word)]:
                    words = list(m.words)
                    words[style] = words[style].replace(head+word, new)
                    t.reject([(d.marks, pos, replace(m, words=words))], label+" "+str(style))
    for span in ((m.binding.start, m.binding.stop), tuple(b.site(inputs[0])["span"])):
        t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{span})], "lender token")
    t.reject([(d.tokens, fn.handle, d.tokens[fn.handle]-{c.written[6:8]})], "callee token")
    for k in ("application", "argument", "operation", "use"):
        t.reject([(d.hir, k, [])], "lost "+k)
        t.reject([(d.hir, k, d.hir[k]*2)], "duplicate "+k)
    t.change(g, "type", "Other")
    t.change(g, "callee", "other::borrow_mut")
    t.change(c.args[1], "move_out", [])
    t.change(inputs[1], "auto_ref", False)
    t.change(i, "kind", "Shared")
    t.change(i, "place", dict(b.events[i]["place"], projection=["deref"]))
    r = b.events[i]
    t.reject([(b.raw["indexed"], str(r["region"]), "{}")], "guard region")
    t.reject([(b.raw["loans"][r["loan"]], "kind", "other")], "guard loan")
    t.change(a, "auto_ref", False)
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(n, "ordinal", 3)
    t.change(out, "callee", "other::deref_mut")
    t.change(out, "type", "&mut Other")
    t.change(end, "successor", [0, 0])
    t.change(stores[-2], "place", dict(b.events[out]["place"], projection=[]))
    t.change(stores[-2], "type", "Other")
    if len(stores) == 3:
        t.change(stores[0], "replace", False)
        t.change(stores[0], "normal", [0, 0])
    else:
        read = checked(b, stores[0])
        t.change(read, "place", dict(b.events[read]["place"], projection=[dict(field=1)]))
    _, _, via = source(b, c, inputs[0], payload)
    if via:
        t.change(via[-1], "callee", "other::deref")
        t.change(via[-2], "move_out", [])


check("refcell_deref_assign_move", 4, 8)
check("shapes/v13_s13_rc_refcell_two_owners", 5, 18)
check("combos/ed2024_let_chain_drops_refcell_before_else", 4, 141)
check("combos/refcell_const_never_static_promoted", 5, 18)
check("combos/refcell_option_box_take_avoids_double_borrow", 4, 55)
check("combos/rc_refcell_list_pop_via_mem_replace", 13, 117)
summary()
