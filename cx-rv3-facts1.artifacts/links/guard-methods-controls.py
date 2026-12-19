"""A short loan on the temporary is different from the outer reborrow."""
from observe_case import Trial, only, replace, summary
from rv3_link_guard_methods import call, guard_methods, guard_user, issued, temporary


def trial(f, o, j):
    t = Trial(guard_methods, f, o, j)
    b = t.b
    g, a, move, d = t.claim[0]
    assert a == j and len(t.claim[1]) == 3
    c = call(b, g)
    orig = issued(b, b.definition(c.args[1]))
    i = issued(b, j)
    mutable = c.function == "borrow_mut"
    end = guard_user(b, i, j, mutable, g)[2]
    method = call(b, end)
    t.detach(0)
    t.detach(1)
    for n in (0, 1):
        ix = t.claim[1][n][0]
        m = t.d.marks[ix]
        t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
        if m.lane:
            t.reject([(t.d.marks, ix, replace(m, lane=""))], "stripped lane")
        if n == 0:
            h = m.endpoints[1]
            key = t.d.temp_bindings[h]
            assert (key.body, key.local) == (o, b.events[g]["place"]["local"])
            t.reject([(b.v[key.local]["source"], "span", [0, 3])], "guard origin")
            t.reject([(t.d.columns, h, "Other")], "guard column")
        else:
            t.wording("*" + m.column + ".", m.column + ".", 2)
            for span in ((m.binding.start, m.binding.stop), tuple(b.site(orig)["span"])):
                t.reject([(t.d.tokens, m.handle, t.d.tokens[m.handle] - {span})], "receiver token")
    t.wording("temporary", "named", 0)
    t.wording("guard " + ("mutably" if mutable else "immutably"), "guard briefly", 0)
    t.wording(method.function, "other", 0)
    t.wording("returns.", "starts.", 0)
    t.wording(c.function, "other", 1)
    t.wording(method.function, "other", 2)
    h = only(x.m.handle for x in b.overlays[1, b.events[g]["place"]["local"]] if temporary(b, c, x.m))
    t.reject([(t.d.tokens, h, t.d.tokens[h] - {c.written[6:8]})], "guard glyph")
    for k in ("application", "argument", "use"):
        t.reject([(t.d.hir, k, [])], "lost " + k)
        t.reject([(t.d.hir, k, t.d.hir[k] * 2)], "duplicate " + k)
    t.change(orig, "place", dict(b.events[orig]["place"], projection=[]))
    t.change(c.args[1], "move_out", [])
    t.change(c.args[1], "copy_type", False)
    t.change(g, "callee", "other::RefCell::" + c.function)
    t.change(g, "type", "std::cell::Ref<'_, Wrong>")
    t.change(g, "successor", [0, 0])
    t.change(i, "place", dict(b.events[i]["place"], projection=["deref"]))
    t.change(i, "kind", "Shared" if mutable else "Mut { kind: Default }")
    t.change(j, "auto_ref", True)
    t.change(j, "op", "Use")
    t.change(move, "move_out", [])
    t.change(move, "copy_type", mutable)
    t.change(move, "ordinal", 2)
    t.change(d, "callee", "other::deref")
    t.change(d, "type", "&mut Other")
    t.change(d, "successor", [0, 0])
    q = b.events[i]
    t.reject([(b.raw["indexed"], str(q["region"]), "")], "guard region")
    t.reject([(b.raw["loans"][q["loan"]], "kind", "other")], "guard loan")
    t.change(method.args[1], "ordinal", 3)
    t.change(method.args[1], "move_out", [])
    t.change(method.result, "callee", "other::invoke")
    t.change(end, "successor", [0, 0])


trial("cell_through_ref_1149", 6, 23)
trial("combos/bool_short_circuit_holds_refcell_temp_to_stmt_end", 4, 12)
trial("combos/bool_short_circuit_holds_refcell_temp_to_stmt_end", 4, 47)
trial("combos/diverging_arm_drops_refcell_guard_while_surviving_path_mutates", 4, 72)
trial("combos/ed2024_if_let_drops_refcell_before_else", 4, 65)
trial("combos/guard_borrows_refcell_temporary", 4, 75)
trial("combos/println_macro_drops_refcell_temp_at_semicolon", 4, 71)
trial("combos/refcell_borrow_copy_extracts_value_releasing_guard", 6, 12)
trial("combos/refcell_borrow_mut_not_two_phase_across_separate_calls", 4, 12)
trial("combos/refcell_borrow_mut_not_two_phase_across_separate_calls", 4, 39)
trial("combos/refcell_option_box_take_avoids_double_borrow", 4, 12)
summary()
