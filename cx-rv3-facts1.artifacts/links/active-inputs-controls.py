"""Hold the reserve, activation and actual call in place one at a time."""
from observe_case import Trial, only, replace, summary
from rv3_borrows import edge_matches
from rv3_inventory import loc
from rv3_link_active_inputs import active_inputs, reading


def one(f, o, i, event, *edits):
    x = Trial(active_inputs, f, o, event)
    b = x.b
    ph, term, cites = reading(b, i)
    assert i == ph.reserve and event in ph.cuts() and x.claim[1] == cites
    x.detach(0)
    for a, z in edits:
        x.wording(a, z, 0)
    j = cites[0][0]
    m = x.d.marks[j]
    x.reject([(x.d.marks, j, replace(m, role="call"))], "role")
    x.reject([(x.d.marks, j, replace(m, endpoints=("other", None)))], "endpoint")
    q = b.events[i]
    l = q["place"]["local"]
    key = b.by_target[j].m.binding
    bind = key.start, key.stop
    for token in (bind, tuple(b.site(i)["span"])):
        x.reject([(x.d.tokens, m.handle, x.d.tokens[m.handle] - {token})], "wrong token")
    x.reject([(x.d.hir, "definition", [])], "definition")
    x.reject([(x.d.hir, "use", [])], "use")
    x.reject([(x.d.hir, "argument", [])], "argument")
    x.reject([(x.d.hir, "application", [])], "application")
    c = ph.invoke
    x.reject([(x.d.hir, "application", [*x.d.hir["application"], c.written])], "ambiguous call")
    if ph.method():
        x.reject([(x.d.hir, "editable", [])], "no mutable binding")
    else:
        x.reject([(b.v[l], "immutable_ref", True)], "immutable source")
    x.reject([(b.v[l], "ty", "&mut ()")], "another type")
    x.change(i, "kind", "Mut { kind: Default }")
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(i, "region", 99999)
    x.change(ph.store, "auto_ref", False)
    x.change(ph.store, "op", "Use")
    x.change(ph.move, "ordinal", 0)
    x.change(ph.move, "move_out", [])
    x.change(ph.move, "copy_type", True)
    x.change(ph.move, "type", "&'?100 mut ()")
    x.change(ph.activate, "place", dict(local=0, projection=[]))
    loan = x.raw["loans"][q["loan"]]
    x.reject([(loan, "activate", loan["at"])], "wrong activation")
    x.reject([(loan, "loan", 99999)], "wrong index")
    x.change(c.result, "callee", "unrelated")
    x.reject([(c.block, "callee", "unrelated")], "wrong target")
    slot = b.events[ph.move]["ordinal"]-1
    x.reject([(c.block["arguments"][slot], "span", [0, 1])], "argument span")
    ends = b.raw["region_exits"]
    after = [b.events[c.result]["successor"], q["loan"]]
    if term == "past return":
        assert after not in ends
        x.reject([(x.raw, "region_exits", [*ends, after])], "early exit")
        now = ", ".join(loc(b.events[n]["at"]) for n in (i, ph.activate))
        x.reject([(b.raw["indexed"], str(q["region"]), now)], "region misses return")
        k = only(e for e in b.kind["LoanEnd"] if edge_matches(b, i, e))
        assert k is not None
    else:
        assert after in ends and ph.end is not None
        x.reject([(x.raw, "region_exits", [e for e in ends if e != after])], "return lacks exit")
        old = b.raw["indexed"][str(q["region"])]
        x.reject([(b.raw["indexed"], str(q["region"]), old + ", " + loc(after[0]))], "borrow still live")
        k = ph.end
    x.change(k, "imaginary", True)


case = "combos/fsm_loop_consume_and_reinit_state"
one(case, 13, 12, 12, ("Middle arm", "Start arm"), ("push_str", "clear"))
one(case, 13, 26, 34, ("Start arm", "Middle arm"))
one("rtfix1_rt29_shadow_while_borrowed", 3, 83, 84, ("label₃", "label₂"))
one("nfix1_mixed_mut_header", 6, 26, 1, ("else branch", "then branch"))
one("edition2024/else_if_ended_borrow_join_1326", 10, 20, 20, ("go is false", "go is true"), ("bump", "pop"))
one("rv3_1957_shared_payload_swap", 4, 43, 48, ("second", "first"), ("swap", "drop"))
one("rv3_1957_shared_payload_swap", 4, 45, 1, ("first", "second"), ("match Some", "match None"))
one("known_bugs/1581_nested_shared_ends", 4, 12, 13, ("k == 0", "k == 1"), ("replace", "swap"))
one("ref_move_copy_wording", 4, 8, 12, ("*r2", "r2"))
one("call_reborrow_kinds", 8, 13, 13, ("*y", "*x"))
one("rv3_issues/1706_reborrow_stored_in_holder", 8, 12, 1, ("*r", "r"))
one("identity_insert", 3, 7, 0, ("insert", "remove"), ("requires mut on x", "requires mut on y"))
one("deref_method_result_assign", 4, 30, 31, ("entry", "get"))
one("dead_loan_note_row_1443", 3, 75, 78, ("as_mut", "as_ref"), ("On this path", "After the loop"))
one("shapes/cxrt1_p22_iter_by_ref", 3, 11, 11, ("by_ref", "collect"))
one("nfix1_neon_p03_callee_name", 5, 36, 2, ("get_mut", "get"))
summary()
