"""A conditional loss and transfer with separate anchors and a shared test."""
from observe_case import Trial, only, replace, summary
from rv3_link_move_calls import move_calls, passage


def check(f, o, i, fn, *, lane=False, condition=None):
    x = Trial(move_calls, f, o, i)
    n, a, l, c = passage(x.b, i)
    assert x.claim[0] == (n, i, a)
    x.detach(0)
    x.detach(1)
    x.wording(fn, "other_call", 0)
    x.wording(fn, "other_call", 1)
    for pos in (0, 1):
        mark = x.claim[1][pos][0]
        m = x.d.marks[mark]
        x.reject([(x.d.marks, mark, replace(m, role="fn"))], "role")
        if pos == 0 and lane:
            assert m.lane
            x.reject([(x.d.marks, mark, replace(m, lane=""))], "stripped lane")
            bad = m.lane.rsplit(".", 1)[0] + (".0" if m.lane.endswith(".1") else ".1")
            x.reject([(x.d.marks, mark, replace(m, lane=bad))], "adjacent lane")
        if condition:
            x.wording(*condition, pos)
    for j in (n, a):
        x.change(j, "move_out", [])
        x.change(j, "ordinal", 25)
        x.change(j, "copy_type", True)
        x.change(j, "type", "Wrong")
    x.change(i, "unsize_slice", True)
    x.change(c.result, "callee", "other::call")
    x.change(c.result, "successor", [0, 0])
    slot = c.block["arguments"][x.b.events[a]["ordinal"] - 1]
    x.reject([(slot, "span", [0, 1])], "other argument")
    for key in ("application", "argument", "use", "definition"):
        x.reject([(x.d.hir, key, [])], "no " + key)
    arrow = x.d.marks[x.claim[1][1][0]]
    glyph = only(t.m for t in x.b.overlays[0, l] if t.m.role == "fn" and t.m.endpoints == arrow.endpoints
                 and t.m.line == arrow.line and t.m.symbols == arrow.symbols)
    x.reject([(x.d.tokens, glyph.handle, set())], "glyph token")
    return x


def remove(x, key):
    x.reject([(x.d.hir, key, [])], "missing " + key)
    x.reject([(x.d.hir, key, x.d.hir[key] * 2)], "ambiguous " + key)


a = check("edition2024/chain_move_then_reassign_247", 4, 4, "consume", lane=True,
          condition=("Some arm", "None arm"))
remove(a, "leg")
remove(a, "operation")
b = check("intR12_chain_part_conditions", 7, 9, "push", lane=True,
          condition=("a is true", "a is false"))
remove(b, "leg")
c = check("match_guard_move_then_reassign_247", 4, 7, "consume", lane=True,
          condition=("Some arm", "None arm"))
remove(c, "guard")
remove(c, "leg")
d = check("rv3_1921_drop_holder_join", 9, 17, "drop", lane=True, condition=("c is true", "c is false"))
remove(d, "operation")
e = check("try_block_drops_1656", 5, 45, "drop", lane=True, condition=("second? succeeds", "second? fails"))
remove(e, "lowered")
f = check("combos/self_consuming_reassign_skips_old_drop", 9, 1, "bump")
f.change(6, "place", dict(local=0, projection=[]))
remove(f, "operation")
g = check("nfix1_neon_p07_opened_drop", 12, 14, "with_tag", lane=True,
          condition=("attach is true", "attach is false"))
remove(g, "operation")
g.change(22, "place", dict(local=0, projection=[]))
h = check("struct_reassign_from_self_1508", 17, 10, "take")
remove(h, "operation")
h.wording("this assignment", "a different assignment", 0)
h.change(20, "place", dict(local=0, projection=[]))
summary()
