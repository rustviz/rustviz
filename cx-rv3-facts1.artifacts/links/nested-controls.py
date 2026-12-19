"""Argument slots, code tokens and returned or reborrowed call outputs."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_calls import call
from rv3_link_nested import nested_results
from rv3_results import parameter, vec_array


def trial(name, owner, i, source, dest):
    x = Trial(nested_results, name, owner, i)
    (first, j), refs, _ = x.claim
    assert first == i
    b = x.b
    inner, outer = call(b, i), call(b, j)
    pos = b.events[j]["ordinal"]
    k = refs[0][0]
    m = x.d.marks[k]
    x.detach(0)
    x.wording(source, "different_origin", 0)
    x.wording(dest, "another_target", 0)
    for key, value in (("role", "arrow"), ("end", 10000), ("column", "wrong"),
                       ("symbols", ("elsewhere", m.symbols[1])), ("symbols", (m.symbols[0], "z")),
                       ("endpoints", ("unrelated", m.endpoints[1]))):
        x.reject([(x.d.marks, k, replace(m, **{key: value}))], key)
    x.reject([(x.d.tokens, m.handle, x.d.tokens[m.handle] - {outer.written[6:8]})], "code token")
    x.reject([(x.d.hir, "argument", [])], "no HIR argument")
    x.reject([(x.d.hir, "application", [])], "no HIR application")
    x.reject([(outer.block["arguments"][pos - 1], "callsite", [0, 1])], "different MIR argument")
    x.reject([(outer.block, "call_source", "OverloadedOperator")], "call source")
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(i, "callee", "wrong")
    x.change(i, "successor", [0, 0])
    x.change(i, "type", "char")
    x.change(j, "place", dict(local=0, projection=[]))
    x.change(j, "copy_type", not b.events[j]["copy_type"])
    x.change(j, "ordinal", 0)
    x.change(j, "move_out", [])
    x.change(j, "type", "char")
    x.change(outer.result, "arity", 13)
    x.change(outer.result, "callee", "other")
    if m.endpoints[1]:
        x.change(outer.result, "place", dict(local=0, projection=[]))
    label = parameter(outer, pos)
    if label:
        formal = only(q for q in x.d.bodies.values() if q["name"] == outer.block["callee"])
        arg = only(q for q in formal["vars"][pos]["names"] if q["name"] == label)
        x.reject([(arg, "place", dict(local=0, projection=[]))], "parameter local")
        x.reject([(arg, "name", "elsewhere")], "other formal")
    if source == "vec!":
        x.reject([(inner.site, "macros", [])], "macro origin")
        index = vec_array(b, inner)
        if index is not None:
            x.change(index, "place", dict(local=0, projection=[]))
    return x


trial("arrow_heads_1316", 14, 0, "String::from", "s in wrap")
trial("closure_mutex_795", 7, 9, "lock", "unwrap")
trial("arrow_tracks_1300", 20, 4, "vec!", "v in collect_returned")
trial("cn1_census_producers", 14, 6, "vec!", "v in else_end")
trial("fub3_break_return", 5, 9, "vec!", "into_iter")
trial("breakless_loop_return_1041", 10, 241, "vec!", "v in esc")

pair = "combos/arm_move_then_destr_assign_restores_both"
left = trial(pair, 4, 0, "String::from", "a in cycle")
right = trial(pair, 4, 1, "String::from", "b in cycle")
left.wording("a in cycle", "b in cycle", 0)
right.wording("b in cycle", "a in cycle", 0)
outer = call(left.b, 3)
first, second = [only(r for r in left.raw["events"] if r == left.b.events[i]) for i in (3, 4)]
left.reject([(first, "ordinal", 2), (second, "ordinal", 1)], "two valid argument ordinals exchanged")
args = left.d.hir["argument"]
a, b = outer.argument(0), outer.argument(1)
left.reject([(left.d.hir, "argument", [b[:4] + a[4:] if r == a else a[:4] + b[4:] if r == b else r
                                       for r in args])], "exchanged HIR argument spans")

branch = trial("box_rebox_branch_1220", 3, 9, "String::from", "Box::new")
branch.wording("When c is true", "When c is false", 0)
trial("box_rebox_branch_1220", 5, 8, "String::from", "Box::new").wording("In the 1 arm", "In the 0 arm", 0)
ref = trial("borrow_through_chain_1266", 3, 17, "last_mut", "unwrap")
ref.change(25, "store", dict(local=0, projection=[]))
ref.change(25, "place", dict(local=5, projection=[]))
ref.change(26, "op", "Use")
clone = trial("borrow_through_chain_1266", 3, 122, "max", "unwrap")
clone.wording("goes to", "moves to", 0)
trial("borrow_through_aggregate_1340", 53, 15, "first_res", "ok")
summary()
