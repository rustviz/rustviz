"""Require the actual iteration and branch. Add --relocated for CP55 jump panels."""
import sys

from observe_case import Trial, only, summary
from rv3_link_branch_ends import branch_ends
from rv3_link_jumps import jumps
from rv3_link_possible import possible
from rv3_scopes import scopes


def branch(name, owner, n, word, wrong, rule=branch_ends):
    x = Trial(rule, name, owner, n)
    b = x.b
    q = b.events[n]
    i, a, read, test = b.placements[b.reasons[n][0]]["via"]
    x.detach(0)
    x.wording(word, wrong)
    x.wording("each pass where", "the final pass where")
    x.change(n, "imaginary", True)
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(a, "op", "Cast")
    x.change(read, "op", "Use")
    x.change(test, "type", "u32")
    block = b.blocks[q["at"][0]]
    x.reject([(block, "targets", [p for p in block["targets"] if p != q["successor"]])], "missing edge")
    x.reject([(block, "tested", dict(local=0, projection=[]))], "different test")
    x.reject([(b.raw, "region_exits", [p for p in b.raw["region_exits"]
                                       if p != [q["successor"], q["loan"]]])], "no loan exit")
    if rule is possible:
        x.wording("possible", "definite")
        x.reject([(b.blocks[b.events[i]["at"][0]], "real", False)], "no route through issuer")


def drop(name, owner, n, at, slot):
    x = Trial(jumps, name, owner, n)
    b = x.b
    x.detach(0)
    x.reject([(x.d.hir, "jump", [])], "missing jump")
    x.reject([(x.d.hir, "cycle", [])], "missing destination")
    x.reject([(b.site(slot), "ends_slot", 0)], "different storage")
    x.reject([(b.site(at), "span", [0, 1])], "different lexical site")
    x.change(at, "normal", [0, 0])
    x.change(at, "drop_live", False)
    x.change(at, "replace", True)
    x.change(at, "tracked", False)
    x.change(at, "glue", False)
    return x


def guarded(at, slot, n):
    x = drop("exit_maybe_init_1436", 6, n, at, slot)
    x.wording(" s ", " other ")
    b = x.b
    r = only(b.peers(b.events[at]["at"], "RuntimeDrop"))
    run = b.events[r]
    k = run["runtime"][0]
    data = only(row for row in x.raw["runtime"] if row["runtime"][0] == k)
    x.reject([(data, "place", dict(local=0, projection=[]))], "different place")
    x.reject([(data, "guard", None)], "unconditional")
    x.reject([(data["guard"], "on", data["guard"]["off"])], "opposite gate")
    x.reject([(data, "glue", False)], "wrong glue")
    x.reject([(data, "cleanup", True)], "unwind only")
    node = only(row for row in x.raw["runtime_graph"] if row["bb"] == k)
    x.reject([(node, "op", "other")], "removed destructor")
    return x


branch("arrow_tracks_1300", 8, 52, "d.len()", "s.len()")
branch("exit_outer_borrow_loop", 3, 29, "created for r", "created for q")
branch("exit_outer_borrow_loop", 4, 29, "d is true", "d is false")
branch("for_break_borrow_end", 3, 100, "borrow of v", "borrow of w")
branch("for_break_borrow_end", 3, 354, "c.len()", "v.len()")
branch("if_exit_borrow_end", 3, 294, "created for w", "created for q")
branch("if_exit_borrow_end", 3, 98, "v.len()", "d.len()")
branch("if_exit_borrow_end", 3, 146, "d.len()", "v.len()")
branch("shapes/str8_loop_repoint_bottom_read_top", 6, 112, "created for w", "created for r", possible)
branch("combos/loop_back_edge_conditional_borrow_extends_lender", 3, 93, "i == 0", "i == 1", possible)
branch("shapes/v13_s30_best_ref_loop", 3, 90, "x > best", "x < best", possible)
if "--relocated" in sys.argv:
    branch("vfix8_while_true_back_edge", 6, 57, "c is true", "c is false")
    trial = drop("break_field_out_1280", 17, 27, 27, 28)
    trial.wording("c is true", "c is false")
    trial.wording("all fields", "some fields")
    trial.wording("Nothing", "Something")
    trial.reject([(trial.b.v[4], "product_fields", 3)], "additional field")
    for j in 9, 14:
        trial.change(j, "move_out", [])
        trial.change(j, "copy_type", True)
    trial.change(27, "absent", [])
    guarded(100, 101, 101).wording("x <= 2", "x > 2")
    for event in (86, 119, 104):
        guarded(86, 104, event).wording("x > 2", "x <= 2")
    for event in (93, 121, 107):
        guarded(93, 107, event).wording("x > 3", "x <= 3")
    trial = Trial(scopes, "for_iterator_continue_outer", 3, 152)
    trial.detach(0)
    trial.wording("continue at L6", "continue at L5")
    trial.wording('s == "a"', 's != "a"')
    trial.reject([(trial.d.hir, "jump", [])], "no continue")
    trial.reject([(trial.d.hir, "cycle", [])], "different header")
summary()
