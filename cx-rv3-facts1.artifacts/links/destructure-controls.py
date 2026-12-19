"""Remove either assignment, a projection, the joining edge or a receipt."""
from observe_case import Trial, only, summary
from rv3_link_destructure import destructure, landing, parts

swap = "combos/destr_assign_swap_no_drop_vs_overwrite_drops"


def trial(file, owner, index, a):
    x = Trial(destructure, file, owner, index)
    b = x.b
    goal = landing(b, a)
    assert goal and x.claim[0][-6:] == goal.steps
    for h in ("definition", "initializer", "use", "operation"):
        x.reject([(b.d.hir, h, [])], "missing " + h)
    for k in {c[0] for c in x.claim[1]}:
        x.detach(next(i for i, item in enumerate(x.claim[1]) if item[0] == k))
    hidden = b.v[b.events[a]["place"]["local"]]
    x.reject([(hidden, "user", False)], "not a hidden binding")
    x.reject([(hidden["pattern"], "span", [0, 1])], "wrong pattern")
    x.change(goal.read, "fields", ["99"])
    for n in goal.steps:
        e = b.events[n]
        x.change(n, "type", "bool")
        if e["k"] == "Move":
            x.change(n, "move_out", [])
            x.change(n, "place", dict(e["place"], projection=[dict(field=99)]))
            x.change(n, "ordinal", 2)
        else:
            x.change(n, "op", "Cast")
            x.change(n, "place", dict(local=0, projection=[]))
    items, pos = parts(b, goal)
    for q in items:
        i = q.operands[pos]
        x.change(i, "ordinal", 99)
        x.change(i, "move_out", [])
        x.change(i, "place", dict(local=0, projection=[]))
        x.change(i, "op", "Use")
        x.reject([(q.shape, "arity", q.shape["arity"] + 1)], "wrong aggregate size")
        product = any(r[4] == b.owner and list(r[:2]) == b.site(q.event)["span"]
                      for r in b.d.hir["product_expr"])
        x.reject([(b.d.hir, "member_expr" if product else "argument", [])], "missing HIR operand")
    return x


a = trial(swap, 8, 3, 11)
assert a.claim[0] == (3, 2, 7, 12, 11, 17, 16, 20, 19)
a.wording("into a temporary", "into a field", 1)
a.wording("value moved from b", "value moved from c", 2)
a.wording("until this assignment", "until another assignment", 0)
a.change(3, "move_out", [])
a.change(3, "place", dict(local=1, projection=[]))
a.change(2, "type", "bool")
a.change(28, "place", dict(local=0, projection=[]))  # other side of the swap
a.reject([(a.d.hir, "editable", [])], "missing permission to restore")
a = trial("combos/generic_mem_swap_vs_destr_assign_swap", 4, 3, 11)
a.wording("until this assignment", "until next time", 0)

a = trial("destructure_cycle_1343", 5, 45, 57)
a.wording("value moved from a", "value moved from c", 2)
a = trial("edition2024/assignment_review_p4", 9, 7, 22)
a.wording("second reassignment", "third reassignment", 2)
a.wording("value moved from c", "value moved from b", 2)
a = trial("ctor_let_950", 16, 2, 6)
a.wording("value moved from k", "value moved from u", 2)

a = trial("combos/destr_assign_into_moved_struct_fields", 6, 3, 10)
assert a.claim[0] == (3, 6, 11, 10, 16, 15, 19, 18)
a.wording("p.a", "p.b")
a.wording("String::from", "String::new")
a.change(3, "callee", "String::new")
a.change(18, "place", dict(local=1, projection=[dict(field=1)]))
a = trial("destructure_assign_literal_temp_1387", 7, 0, 7)
a.wording("result of make", "result of take")
a.change(0, "callee", "other")
a.reject([(a.d.hir, "application", [])], "no application")

a = trial("destructuring_assign_branches_1253", 3, 26, 18)
a.wording("c is true", "c is false", 2)
a.wording("else branch", "then branch", 5)
a.wording("value moved from t", "value moved from s", 5)
a.change(14, "move_out", [])
a.change(9, "move_out", [])
a = trial("destructuring_assign_loop_1253", 3, 19, 19)
assert a.claim[0] == (9, 8, 11, 15, 14, 17, 20, 19, 25, 24, 28, 27)
a.wording("c is false", "c is true", 3)
a.wording("into a temporary", "into a local", 4)
a.wording("value moved from t", "value moved from s", 5)
cut = a.b.blocks[a.b.events[16]["at"][0]]
a.reject([(cut, "targets", cut["targets"] + [[0, 0]])], "alternate normal path")
a = trial("destructuring_assign_block_1253", 6, 38, 30)
a.wording("d is true", "d is false", 5)
a.change(26, "move_out", [])
summary()
