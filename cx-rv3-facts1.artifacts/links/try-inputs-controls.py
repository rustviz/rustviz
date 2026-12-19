"""Keep the operand, the two selected projections and the return in one body."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_calls import call
from rv3_link_try import alternatives, operator
from rv3_link_try_inputs import questions
from rv3_transfers import using


def inspect(f, owner, n, j):
    x = Trial(questions, f, owner, n)
    b = x.b
    targets = set()
    for p, (target, *_) in enumerate(x.claim[1]):
        if target in targets:
            continue
        targets.add(target)
        m = x.d.marks[target]
        x.detach(p)
        for key, value in (("role", "title"), ("end", m.line+1)):
            x.reject([(x.d.marks, target, replace(m, **{key: value}))], key)
    c, arg, maker = operator(b, j)
    (success, value), (fail, error), (test, discr) = alternatives(b, c)
    x.reject([(x.d.hir, "question", [])], "missing question mark")
    x.reject([(c.site, "lowering", [])], "not a question")
    x.reject([(c.block, "lang", "FromResidual")], "wrong branch call")
    x.change(j, "callee", "other")
    x.change(j, "type", "wrong")
    x.change(arg, "move_out", [])
    x.change(arg, "ordinal", 2)
    x.change(maker, "type", "wrong")
    x.change(discr, "input", b.events[arg]["place"])
    x.change(test, "ordinal", 1)
    x.change(value, "place", b.events[error]["place"])
    x.change(error, "place", b.events[value]["place"])
    x.change(fail, "type", "wrong")
    x.change(success, "constant", True)
    op = using(b, maker)
    if op is not None and b.events[op]["place"]["projection"]:
        e = b.events[op]
        x.reject([(x.d.hir, "use", [])], "missing local use")
        x.change(op, "place", e["place"] | {"projection": e["place"]["projection"][:-1]})
        x.change(op, "copy_type", not e["copy_type"])
        x.change(op, "move_out", [] if e["move_out"] else [0])
        x.change(op, "ordinal", 1)
        x.change(maker, "constant", True)
    if x.claim[2].startswith("failure"):
        _, _, r, put, sent, ret = x.claim[0]
        end = call(b, ret)
        x.change(r, "copy_type", not b.events[r]["copy_type"])
        x.change(put, "op", "Cast")
        x.change(sent, "ordinal", 2)
        x.change(sent, "move_out", [])
        x.change(sent, "place", b.events[r]["place"])
        x.change(ret, "place", b.events[sent]["place"])
        x.change(ret, "type", "wrong")
        x.change(ret, "callee", "wrong")
        x.reject([(end.block, "lang", "TryBranch")], "wrong residual call")
        x.reject([(end.block, "arguments", [b.site(j)])], "wrong residual span")
        if b.raw["kind"] == "Closure":
            parent = x.d.bodies[b.owner]
            creation = only(e["aggregate"] for e in parent["events"] if e.get("aggregate")
                            and e["aggregate"].get("owner") == b.body)
            x.reject([(creation, "owner", b.owner)], "different closure")
            x.reject([(x.d.hir, "closure", [])], "missing closure extent")
    if len(targets) == 3:
        x.reject([(x.d.hir, "initializer", [])], "missing let")
        x.reject([(x.d.hir, "definition", [])], "missing binding")
        x.reject([(x.d.hir, "application", [])], "missing application")
        x.reject([(x.d.hir, "argument", [])], "missing receiver")
        x.change(maker, "callee", "other")
        x.change(maker, "arity", 0)
        x.wording("success value from ?", "failure value from ?", 1)
        x.wording("success payload", "failure payload", 2)
        x.wording("? operator", "other operator", 0)
    return x


boxed = "known_bugs/1699_try_projected_place"
inspect(boxed, 4, 5, 7).wording("moved from *moved", "moved from moved")
inspect(boxed, 5, 8, 9).wording("**nested", "*nested")
inspect(boxed, 9, 34, 36).wording("**nested_copy", "*nested_copy")
inspect(boxed, 9, 52, 55).wording("*shared", "shared")
inspect(boxed, 14, 36, 31).wording("After two ? operations succeed", "When ? succeeds")
inspect(boxed, 14, 41, 31).wording("next fails", "next succeeds")
inspect(boxed, 6, 17, 7).wording("On the failure branch", "On the success branch")
inspect("rv3_custom_try_value_flow", 18, 13, 3).wording("early", "later")
inspect("control_flow_try_1607", 5, 13, 3).wording("On the failure branch", "On the success branch")
inspect("fub3_reserved_end", 3, 42, 19).wording("result is Err", "result is Ok")
inspect("vfix1_closure_two_questions", 4, 78, 60).wording("next fails", "next succeeds")
inspect("vfix1_closure_question_in_map", 4, 92, 74).wording("each pass", "every exit")
inspect("try_in_branch", 3, 20, 23).wording("first", "last", 0)
inspect("try_in_branch", 3, 45, 23).wording("flag is true", "flag is false", 0)
inspect("edition2024/rv3_1955_13", 6, 26, 30).wording("mutable", "immutable", 2)
inspect("combos/enum_try_op_after_partial_move", 10, 51, 26).wording("Pair", "Other", 1)
summary()
