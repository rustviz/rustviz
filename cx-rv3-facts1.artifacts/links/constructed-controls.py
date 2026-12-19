"""A construction receipt must identify one occurrence in both styles."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_calls import call
from rv3_link_constructed import constructed


def trial(name, body, i):
    x = Trial(constructed, name, body, i)
    ids, refs, _ = x.claim
    b = x.b
    j = ids[ids.index(i) + 1]
    c = call(b, j)
    k = refs[0][0]
    m = x.d.marks[k]
    x.detach(0)
    x.wording(c.target() + " receives", "another receives", 0)
    x.wording("receives", "loses", 0)
    x.wording(c.target() + " receives", "When imaginary is true, " + c.target() + " receives", 0)
    for key, value in (("end", 9999), ("role", "dot"), ("column", "other"),
                       ("endpoints", ("9", m.endpoints[1])), ("symbols", ("q", m.symbols[1])),
                       ("symbols", (m.symbols[0], "different"))):
        x.reject([(x.d.marks, k, replace(m, **{key: value}))], key)
    x.reject([(x.d.tokens, m.handle, x.d.tokens[m.handle] - {c.written[6:8]})], "call token")
    x.reject([(x.d.hir, "argument", [])], "HIR inputs")
    x.reject([(x.d.hir, "application", [])], "HIR application")
    x.reject([(c.block, "call_source", "OverloadedOperator")], "call source")
    x.change(c.result, "callee", "wrong")
    x.change(c.result, "arity", 255)
    for a, r in zip(ids[::2], ids[1::2], strict=True):
        pos = b.events[r]["ordinal"]
        s = b.events[a]["aggregate"]
        x.wording("receives " + s["name"], "receives Other", 0)
        x.reject([(c.block["arguments"][pos - 1], "span", [0, 1])], "input span")
        x.reject([(c.block["arguments"][pos - 1], "callsite", [0, 1])], "input provenance")
        x.change(a, "op", "Use")
        x.change(a, "type", "u32")
        x.change(a, "place", dict(local=0, projection=[]))
        for key, val in (("name", "Wrong"), ("adt", "Other"), ("kind", "array"),
                         ("arity", 91), ("constants", [91]), ("fields", ["missing"])):
            x.change(a, "aggregate", dict(s, **{key: val}))
        x.change(r, "copy_type", True)
        x.change(r, "type", "u32")
        x.change(r, "move_out", [])
        x.change(r, "ordinal", 0)
        x.change(r, "place", dict(local=0, projection=[]))
    return x


trial("arrow_heads_1316", 14, 101)
trial("box_zst_drop_1608", 7, 1)
trial("combos/btree_prune_one_child_drop_flag", 17, 1)
trial("combos/enum_let_chain_partial_consumption", 10, 4).wording("argument 2", "argument 1", 0)
trial("bkfix3_review", 23, 23).wording(" as argument 2", "", 0)
trial("p4_iterator_review", 32, 60)
trial("rv3_write_targets", 11, 31)
trial("call_arg_branch_value_1174", 6, 56)
named = trial("combos/bst_rotate_reinit_moved_child", 14, 3)
named.reject([(named.d.hir, "member_expr", [])], "missing fields")
trial("combos/try_op_in_destr_assign_rhs_preserves_old_lhs_on_none", 9, 3).wording(
    "Some(…) as argument 3", "Some(…) as argument 2", 0)
for f, o, i in (("try_two_operands_on_a_line", 4, 0), ("tuple_scrutinee_drops", 10, 118),
                ("combos/destr_assign_array_pattern_swaps_and_drops_old", 10, 0)):
    x = trial(f, o, i)
    a, j, d, z = x.claim[0]
    first, second = [only(r for r in x.raw["events"] if r == x.b.events[n]) for n in (j, z)]
    x.reject([(first, "ordinal", 2), (second, "ordinal", 1)], "exchange argument ordinals")
    x.wording(" as argument 2", "", 0)
    x.wording(" as argument 2", " as argument 3", 0)
    c = call(x.b, j)
    arg, other = c.argument(0), c.argument(1)
    x.reject([(x.d.hir, "argument", [other[:4] + arg[4:] if r == arg else
                                     arg[:4] + other[4:] if r == other else r
                                     for r in x.d.hir["argument"]])], "exchanged HIR slots")
summary()
