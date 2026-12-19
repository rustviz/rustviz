"""The successful arm must produce exactly the value that is received."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_calls import call
from rv3_link_success import success_bindings
from rv3_link_try import alternatives, operator


def test(file, owner, put, j):
    x = Trial(success_bindings, file, owner, put)
    b = x.b
    t = x.claim[1][0][0]
    m = x.d.marks[t]
    x.detach(0)
    for key, value in (("role", "line"), ("end", m.line + 1), ("endpoints", ("wrong", None))):
        x.reject([(x.d.marks, t, replace(m, **{key: value}))], key)
    x.reject([(x.d.hir, "question", [])], "no written question")
    c, arg, maker = operator(b, j)
    (i, n), (k, fail), (switch, discr) = alternatives(b, c)
    first, slot, r, dest, *more = x.claim[0]
    assert (n, i, put) == (first, slot, dest)
    x.change(arg, "ordinal", 0)
    x.change(arg, "move_out", [])
    x.change(maker, "type", "wrong")
    x.change(j, "callee", "std::ops::Try::from_output")
    x.reject([(c.block, "lang", "FromResidual")], "different lang item")
    x.reject([(c.site, "lowering", [])], "different lowering")
    x.reject([(c.block, "arguments", [c.site])], "different operand")
    x.change(discr, "input", b.events[arg]["place"])
    x.change(switch, "ordinal", 1)
    x.change(fail, "place", b.events[n]["place"])
    x.change(k, "type", "wrong")
    x.change(n, "place", b.events[fail]["place"])
    x.change(i, "constant", True)
    x.change(r, "place", b.events[i]["place"] | {"projection": ["deref"]})
    for pos in (r, n):
        x.change(pos, "ordinal", 1)
        x.change(pos, "copy_type", not b.events[pos]["copy_type"])
        x.change(pos, "move_out", [] if b.events[pos]["move_out"] else [0])
    x.change(put, "type", "wrong")
    x.change(put, "op", "Cast")
    if not more:
        x.reject([(x.d.hir, "initializer", [])], "missing initializer")
        x.reject([(x.d.hir, "definition", [])], "missing binding token")
        x.wording("success payload", "error payload")
        x.wording("? succeeds", "? fails")
        if not b.events[n]["copy_type"]:
            x.wording("location empty", "location full")
        return x
    sent, = more
    outer = call(b, sent)
    pos = b.events[sent]["ordinal"]
    x.change(sent, "ordinal", 0)
    x.change(sent, "move_out", [])
    x.change(sent, "copy_type", False)
    x.change(outer.result, "callee", "other")
    x.change(outer.result, "arity", 0)
    x.reject([(x.d.hir, "use", [])], "lost binding")
    x.reject([(outer.block["arguments"][pos - 1], "span", [0, 1])], "wrong argument extent")
    x.reject([(x.d.hir, "argument", [a for a in x.d.hir["argument"] if a != outer.argument(pos - 1)])],
             "missing HIR slot")
    x.wording("success value for", "error value for")
    x.wording("success value from ?", "success value from another ?")
    if outer.written[-1] == "method":
        x.reject([(outer.block, "method", False)], "missing receiver")
        recv, store, moved = b.placements[b.reasons[put][0]]["via"][:3]
        x.change(recv, "place", dict(local=0, projection=[]))
        x.change(store, "auto_ref", False)
        x.change(moved, "move_out", [])
        x.wording("parse", "check")
        x.wording("push", "insert")
    return x


projected = "known_bugs/1699_try_projected_place"
test(projected, 4, 13, 7)
test(projected, 9, 17, 7).wording("a copy", "a move")
test("borrow_through_aggregate_1340", 47, 52, 42)
test("rv3_closure_call_results", 19, 17, 11)
test("fub3_reserved_end", 3, 32, 19)
test("fub3_reserved_end", 3, 68, 59).wording("After two ? operations succeed", "When ? succeeds")
both = "known_bugs/1736_try_call_arguments"
x = test(both, 4, 53, 47)
x.wording("_a in make", "_b in make")
x.wording("After two ? operations succeed", "When ? succeeds")
x = test(both, 4, 71, 58)
x.wording("_b in make", "_a in make")
x.wording("After two ? operations succeed", "When ? succeeds")
summary()
