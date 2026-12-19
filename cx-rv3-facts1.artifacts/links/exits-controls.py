"""Storage, explicit jumps and retained whole-value drops."""
from observe_case import Trial, only, replace, summary
from rv3_link_exits import exits


def trial(file, body, index, end):
    a = Trial(exits, file, body, index)
    for j, (target, *_) in enumerate(a.claim[1]):
        a.detach(j)
        m = a.d.marks[target]
        a.reject([(a.d.marks, target, replace(m, endpoints=("other", None)))], "endpoint")
        a.reject([(a.d.marks, target, replace(m, role="line"))], "role")
        a.wording("scope", "parking", j)
    key = a.d.marks[a.claim[1][0][0]].binding
    handle = a.d.marks[a.claim[1][0][0]].handle
    a.reject([(a.d.tokens, handle, a.d.tokens[handle] - {(key.start, key.stop)})], "missing binder token")
    a.reject([(a.b.site(end), "ends_slot", 0)], "storage of other local")
    a.reject([(a.b.site(end), "span", [0, 1])], "other closing span")
    a.change(end, "place", dict(local=0, projection=[]))
    return a


def drop(a):
    i, j = a.claim[0]
    a.change(i, "tracked", False)
    a.change(i, "glue", False)
    a.change(i, "initialized", [])
    a.change(i, "replace", True)
    a.change(i, "normal", [0, 0])
    event = a.b.events[j]
    op = only(e for e in a.raw["runtime"] if dict(e, k="RuntimeDrop") == event)
    a.reject([(op, "guard", {"flag": 42})], "conditional drop")
    a.reject([(op, "place", dict(local=0, projection=[]))], "other runtime place")
    a.reject([(op, "glue", False)], "runtime glue")
    node = only(x for x in a.raw["runtime_graph"] if x["bb"] == op["runtime"][0])
    a.reject([(node, "op", "goto")], "runtime subtree")
    a.wording("dropped", "retained", 0)


a = trial("block_break_local_1288", 12, 8, 16)
drop(a)
assert a.claim[0] == (8, 25)
a.wording("c is true", "c is false", 0)
a.wording("c is false", "c is true", 1)
a.reject([(a.d.hir, "jump", [])], "no break")
a.reject([(a.d.hir, "initializer", [])], "no block result")
a.reject([(a.b.blocks[3], "targets", [*a.b.blocks[3]["targets"], [0, 0]])], "extra continuation")
a = trial("combos/break_outer_labeled_loop_drops_two_nested_scopes", 8, 87, 78)
drop(a)
a.change(68, "unit", False)
a.change(68, "constant", False)
a.reject([(a.d.hir, "cycle", [])], "missing loop")
target = a.claim[1][0][0]
mark = a.d.marks[target]
assert (mark.line,mark.lane) == (13,"52.0") and all("_g_inner" in w for w in mark.words)
a.reject([(a.d.marks, target, replace(mark, lane=""))], "path with no lane")
a.wording("_g_inner", "_g_outer", 0)
a = trial("branch_destructure_lenders_1405", 6, 440, 440)
a.wording("None arm", "Some arm", 1)
a.reject([(a.d.hir, "leave", [])], "missing return")
a.change(302, "place", dict(local=1, projection=[]))
a = trial("branch_destructure_lenders_1405", 6, 439, 440)
drop(a)
a = trial("combos/try_op_inside_labeled_block_targets_fn_not_block", 8, 34, 34)
assert len(a.claim[1]) == 3
a.reject([(a.d.hir, "question", [])], "no residual")
a.wording("? succeeds", "? fails", 1)
a.wording("? fails", "? succeeds", 2)
a = trial("combos/closure_created_inside_let_chain_borrows_first_binding", 3, 36, 36)
assert a.claim[0] == (36, 38)
a.reject([(a.b.site(38), "ends_slot", 0)], "lost second end")
a.reject([(a.d.hir, "test", [])], "missing let test")
a.reject([(a.b.blocks[5], "tested", None)], "no switch operand")
a.reject([(a.b.blocks[5], "targets", [[6, 0]])], "lost edge")
a.reject([(a.b.blocks[6], "targets", [])], "bypass scope end")
a.reject([(a.b.blocks[6], "targets", [[5, 0]])], "cycle")
a.change(8, "place", dict(local=0, projection=[]))
a = trial("assign_branch_struct_fields_1483", 9, 74, 74)
a.wording("c is true", "c is false", 0)
handle = a.d.marks[673].handle
a.reject([(a.d.declared, handle, [])], "no linked declarations")
a.reject([(a.d.legs, (9, "83.0"), (0, 1, *a.d.legs[9, "83.0"][2:]))], "other arm")
a = trial("loop_body", 4, 21, 21)
a.wording("n >= 3", "n > 3", 0)
a.reject([(a.d.hir, "jump", [])], "no break")
summary()
