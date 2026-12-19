"""Storage deaths and retained drops at break, continue and fallthrough.

Use --relocated in addition to TAG for panels with the CP55 jump moves.
"""
from dataclasses import replace
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, summary
from rv3_inventory import loc
from rv3_link_jumps import decisions, jumps, route
from rv3_paths import written_row


class Shared(Trial):
    # An earlier rule now has sufficient evidence to make the same
    # statement. Check the exact premise list, event IDs, targets,
    # sentence intervals and both reason strings. Continue challenging
    # the jump rule separately, even though it runs later in prove().
    def check_production(self, full, name, owner, index):
        ids, refs, reason = self.claim
        if index == 69:
            assert reason == "retained drop at written break"
            other = only(i for i,m in enumerate(self.d.marks)
                         if m.binding == self.d.marks[refs[0][0]].binding and m.line == 15
                         and m.hit and all(w.startswith("When i != 0 or j != 1, _g_inner goes out of scope.")
                                           for w in m.words))
            assert other is not None
            refs = [*refs, (other, [0,1], [0,1])]
            why = "retained drop at a distinct exit"
        elif index in (71, 56):
            assert reason == "retained drop after skipping a conditional jump"
            why = "drop whole"
        else:
            assert index in (73, 58)
            assert reason == "scope end after skipping a conditional jump"
            why = "lexical end on each arrival"
        for event in ids:
            assert [full.conclusions[k] for k in full.reasons[event]] == [[ids, refs, why]]


def trial(name, owner, event, word, wrong, *, fall=False, via=Trial):
    x = via(jumps, name, owner, event)
    b, d = x.b, x.d
    ids, refs, why = x.claim
    x.detach(0)
    t = refs[0][0]
    m = d.marks[t]
    for attr, value in (("role", "line"), ("end", m.line+1), ("endpoints", ("wrong", None))):
        x.reject([(d.marks, t, replace(m, **{attr: value}))], attr)
    x.wording(word, wrong, 0)
    x.wording("scope.", "storage.", 0)
    if len(ids) == 2:
        drop, retained = ids
        op = b.events[drop]
        n = only(b.peers(op["normal"], "ScopeEnd", op["place"]))
        assert b.events[retained]["k"] == "RuntimeDrop"
        x.wording("dropped.", "moved.", 0)
        x.change(drop, "normal", [0, 0])
        x.change(drop, "drop_live", False)
        x.change(drop, "replace", True)
        x.change(drop, "tracked", False)
        x.change(drop, "initialized", [])
        runtime = only(e for e in x.raw["runtime"] if e["runtime"] == b.events[retained]["runtime"])
        x.reject([(runtime, "glue", False)], "missing destructor")
        x.reject([(runtime, "place", dict(local=0, projection=[]))], "different destruction")
        graph = only(r for r in x.raw["runtime_graph"] if r["bb"] == runtime["runtime"][0])
        x.reject([(graph, "op", "other")], "retained call removed")
    else:
        n, = ids
    l = b.events[n]["place"]["local"]
    x.reject([(b.site(n), "ends_slot", 0)], "wrong storage")
    x.reject([(b.site(n), "macros", ["expansion"])], "synthetic closing span")
    x.reject([(b.v[l], "names", [])], "unbound local")
    x.reject([(b.v[l]["source"], "span", [0, 1])], "different declaration")
    x.reject([(d.hir, "cycle", [])], "missing loop")
    x.reject([(d.hir, "jump", [])], "no branch exit")
    if fall:
        assert "skipping" in why
        other = only(i for i in b.users[l] if b.events[i]["k"] == "ScopeEnd" and i != n)
        x.reject([(b.site(other), "ends_slot", 0)], "uncorrelated jump")
        x.reject([(b.sites[loc(b.blocks[b.events[n]["at"][0]]["end"])], "span", [0, 0])],
                 "not a fallthrough")
    else:
        other = n
        x.reject([(d.marks, t, replace(m, line=written_row(b, n), end=written_row(b, n)))],
                 "substituted closing brace")
    jp, loop, witness = only(route(b, other, d.hir["jump"]))
    index = d.hir["jump"].index(jp)
    for offset, wrong_part in ((0, jp[0]+1), (2, 999), (4, -1), (6, -1), (7, "return")):
        corrupt = list(d.hir["jump"])
        corrupt[index] = (*jp[:offset], wrong_part, *jp[offset+1:])
        x.reject([(d.hir, "jump", corrupt)], "jump component " + str(offset))
    if jp[-1] == "break":
        x.reject([(b.site(witness), "span", [0, 1])], "unrelated write")
        x.reject([(b.site(witness), "macros", ["expansion"])], "generated write")
        x.change(witness, "place", b.events[other]["place"])
        if b.events[witness].get("unit"):
            x.change(witness, "constant", False)
    else:
        x.reject([(d.legs, key, (*r[:8], -2, -1, *r[10:]))
                  for key, r in d.legs.items() if key[0] == b.owner], "wrong branch condition")
        headers = [b.sites[loc(bb["end"])] for bb in b.blocks
                   if tuple(b.sites[loc(bb["end"])]["span"]) == loop[:2]]
        x.reject([(s, "span", [0, 0]) for s in headers], "different latch destination")
    for _, _, k, _, _ in decisions(b, other, jp) or ():
        x.reject([(b.blocks[k], "tested", dict(local=0, projection=[]))], "different switch input")
        if fall:
            x.reject([(b.blocks[k], "targets", [[0, 0]])], "missing opposite edge")
    return x


def stale():
    # The two loops both write n. Splice the obsolete test from the
    # first loop into a continuation of the second. It is a genuine
    # prior decision on the MIR path and no longer describes n here.
    folder = base / sys.argv[1]
    d = rb.Drawing(folder, folder / "loop_break_value_local.rs.z")
    b = Body(d, d.bodies[3], list(pointer_targets(d)))
    target = only(t.target for t in b.participants[b.events[55]["place"]["local"]]
                  if t.m.role == "dot" and t.m.line == 23)
    m = d.marks[target]
    head = "When n == 3 and (n == 6) is false, j goes out of scope. "
    d.marks[target] = replace(m, words=[head + "Its resource is dropped.", head + "Resource dropped."])
    b = Body(d, d.bodies[3], list(pointer_targets(d)))
    jumps(b)
    assert not any(b.reasons[i] for i in (35, 55, 111))
    print("withheld obsolete n before the second loop")


stale()
if "--relocated" not in sys.argv:
    trial("arm_join_boundaries_1966", 15, 16, "flag is true", "flag is false")
    trial("combos/list_labeled_loop_break_value", 10, 47, "matching Cons", "matching Nil")
    trial("combos/reinit_moved_field_before_continue_outer", 6, 164, "j == 0", "i == 0")
    trial("crfix3_labeled_continue_break", 3, 65, "j == i", "j != i")
    if "--prior" in sys.argv:
        trial("copy_local_exit_scope_1348", 6, 41, "x <= 2", "x < 2")
    else:
        local = trial("copy_local_exit_scope_1348", 6, 41, "x > 1", "x >= 1")
        local.wording("x > 1", "x < 2", 0)
    trial("exit_loop_body_all_exit", 3, 48, "*x == 0", "*x == 1")
    trial("exit_loop_body_all_exit", 3, 56, "is false", "is true")
    trial("exit_break_continue_drops", 4, 80, "the 2 arm", "the 3 arm")
    trial("for_break_drops", 3, 91, "copy.is_empty()", "w.is_empty()")
    if "--prior" in sys.argv:
        trial("for_iterator_continue_outer", 4, 118, "On this path", "After the loop")
    else:
        outer = trial("for_iterator_continue_outer", 4, 118, 'In the if s == "x" branch', "After the loop")
        outer.wording('s == "x"', 's == "y"', 0)
    trial("or_pattern_while_let_different_places", 3, 56, "x goes out", "y goes out")
else:
    nested = "combos/break_outer_labeled_loop_drops_two_nested_scopes"
    both = "combos/continue_after_moving_outer_var_rejected_unlike_loop_local"
    inner = trial(nested, 8, 69, "On each pass where i == 0 and j == 1", "After the loop", via=Shared)
    inner.wording("i == 0", "i != 0", 0)
    inner.wording("j == 1", "j != 1", 0)
    trial(nested, 8, 71, "i != 0", "i == 0", fall=True, via=Shared)
    trial(nested, 8, 73, "j != 1", "j == 1", fall=True, via=Shared)
    trial(both, 3, 56, "flag is false", "flag is true", fall=True, via=Shared)
    trial(both, 3, 58, " or ", " and ", fall=True, via=Shared)
    trial("combos/labeled_loop_unwraps_option_box_chain_with_break_value", 6, 53,
          "is false", "is true", fall=True)
    trial("break_field_out_1280", 12, 17, "c is true", "c is false")
    trial("loop_break_value_receivers", 4, 25, "y ", "x ")
    trial("scope_drop_review", 30, 49, "skip is true", "skip is false")
    loop = trial("combos/reinit_moved_field_before_continue_outer", 6, 157, "j == 0", "i == 0")
    loop.wording("iterator’s next", "iterator’s previous")
summary()
