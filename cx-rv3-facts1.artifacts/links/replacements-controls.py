"""A replacement needs its source, the whole value, and exactly these members."""
from observe_case import Trial, summary
from rv3_link_replacements import replacement, whole_replacements


def trial(name, owner, n):
    x = Trial(whole_replacements, name, owner, n)
    ids, links, _ = x.claim
    b = x.b
    j, moved, a = ids[-3:]
    q, read = replacement(b, a)
    assert j == q.event and read == moved
    x.reject([(b.d.hir, "operation", [])], "no assignment")
    x.reject([(b.d.hir, "use", [])], "no destination use")
    product = any(r[4] == b.owner and list(r[:2]) == b.site(j)["span"]
                  for r in b.d.hir["product_expr"])
    x.reject([(b.d.hir, "member_expr" if product else "argument", [])], "no HIR slots")
    x.reject([(q.shape, "arity", q.shape["arity"] + 1)], "different product arity")
    x.reject([(q.shape, "adt", "Other")], "wrong ADT")
    for i in ids:
        e = b.events[i]
        if e["k"] == "Borrow":
            x.change(i, "store", dict(local=0, projection=[]))
            continue
        x.change(i, "place", dict(local=0, projection=[]))
        x.change(i, "type", "bool")
        if e["k"] in ("Move", "Copy"):
            x.change(i, "ordinal", 100)
            if not e["copy_type"]:
                x.change(i, "move_out", [])
        elif e["k"] == "CallResult":
            x.change(i, "callee", "other")
        else:
            x.change(i, "op", "Cast")
    # An arrow at the origin may have an independent equivalent dot.
    # Test each receiving mark, and check those origins separately.
    for k in {r[0] for r in links}:
        t = b.by_target[k]
        if t.m.binding and t.m.binding.local == b.events[a]["place"]["local"]:
            x.detach(next(i for i, item in enumerate(links) if item[0] == k))
    return x


a = trial("basic_match", 9, 15)
a.wording("Apple payload", "Pear payload")
a.wording("Apple arm", "Banana arm", 0)
a.wording("copy of z", "copy of y", 1)
a.detach(0)
a = trial("combos/fsm_loop_consume_and_reinit_state", 13, 45)
a.wording("Middle payload", "Start payload")
a.wording("value moved from s", "value moved from v", 0)
a.wording("Start arm", "Middle arm", 1)
a.detach(0)
a = trial("combos/at_bind_ref_in_let_else_keeps_whole_and_field_borrowed", 3, 12)
a.wording("(*opt)", "opt")
a.wording("None arm", "Some arm")
a.change(10, "place", dict(local=1, projection=[]))
a = trial("combos/cond_init_option_box_moved_in_later_arm", 3, 13)
a.wording("Box::new", "Box::other")
a.wording("make is true", "make is false")
a = trial("box_payload_reassign_893", 7, 256)
a.wording("(*bp).a", "(*bp).b")
a.wording("whole value", "unused value")
a.change(255, "place", dict(local=63, projection=[]))
a = trial("chain_wording_other_fn_1002", 6, 21)
a.wording("p.n", "p.name", 2)
a.wording("c is false", "c is true", 0)
a.wording("whole value", "copy", 1)
cut = a.b.blocks[a.b.events[16]["at"][0]]
a.reject([(cut, "targets", [*cut["targets"], [0, 0]])], "different normal target")
a = trial("edition2024/progen_1906_1127_remaining_01", 6, 37)
a.wording("p.b", "p.a", 4)
a.wording("value moved from s", "value moved from z", 1)
a.wording("tests false then true", "tests true then false", 3)
a.detach(0)
a = trial("borrow_struct_overwrite_whole", 16, 40)
assert a.claim[0] == (18, 19, 37, 27, 28, 38, 36, 40, 39)
a.detach(0)
a.detach(3)
a.wording("reference to z", "reference to x", 2)
a.wording("p.b", "p.a", 4)
a.change(20, "place", dict(local=0, projection=[]))
a.change(29, "place", dict(local=0, projection=[]))
a = trial("combos/arm_move_followed_by_reinit_conditional_drop_flag", 8, 14)
a.wording("a constant", "a reference")
a.wording("a Guard", "an Other")
a = trial("combos/assign_drop_vs_mem_replace_drop_point_shift", 10, 5)
a.wording("a.0", "a.1")
summary()
