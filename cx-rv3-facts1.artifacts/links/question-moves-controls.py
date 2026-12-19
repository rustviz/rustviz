"""An owned success must reach the place on the glyph's actual endpoint."""
from observe_case import Trial, only, replace, summary
from rv3_link_question_moves import (alternatives, argument, call, converted, forward,
                                     indexed, operator, question_moves, sole)


def check(f, o, i):
    t = Trial(question_moves, f, o, i)
    b = t.b
    seen = set()
    for a, (target, *bounds) in enumerate(t.claim[1]):
        m = b.d.marks[target]
        if target not in seen:
            seen.add(target)
            t.detach(a)
            for key, val in (("role", "title"), ("symbols", ("other", "")), ("end", m.end + 1)):
                t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
            if m.role == "fn":
                t.reject([(b.d.marks, target, replace(m, handle="unrelated"))], "glyph")
        for style, (start, size) in enumerate(bounds):
            for k in range(start, start + size):
                cue, text = b.by_target[target].words[style][k]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Other event.")
                t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
    arg = sole(b, i)
    j = call(b, arg).result
    c, _, _ = operator(b, j)
    plus, minus, test = alternatives(b, c)
    r, w = forward(b, c, plus)
    err, stage, copy, put, sent, ret = converted(b, c, plus, minus)
    t.reject([(b.d.hir, "question", [])], "question span")
    t.reject([(b.d.hir, "application", [])], "call expression")
    t.reject([(b.site(i), "callsite", [0, 1])], "callee span")
    t.reject([(c.block, "lang", "other")], "branch method")
    t.reject([(call(b, ret).block, "lang", "other")], "residual method")
    t.change(i, "callee", "other")
    t.change(i, "type", "Other")
    t.change(i, "successor", [0, 0])
    t.change(arg, "ordinal", 0)
    t.change(arg, "move_out", [])
    t.change(arg, "copy_type", True)
    t.change(j, "type", "Other")
    t.change(j, "successor", [0, 0])
    for n in (plus[1], err):
        p = b.events[n]["place"]
        tag = 1 - p["projection"][0]["downcast"]
        t.change(n, "place", dict(local=p["local"], projection=[dict(downcast=tag), dict(field=0)]))
        t.change(n, "fields", ["1"])
        t.change(n, "type", "Other")
    t.change(plus[1], "move_out", [])
    t.change(r, "move_out", [])
    t.change(w, "op", "Ref")
    t.change(put, "op", "Ref")
    t.change(copy, "k", "Move")
    t.change(sent, "ordinal", 0)
    t.change(ret, "place", dict(local=1, projection=[]))
    t.change(ret, "callee", "other")
    m = b.by_target[t.claim[1][0][0]].m
    h = m.endpoints[1]
    if not h:
        if outer := argument(b, w):
            n, use, _ = outer
            t.change(n, "ordinal", 0)
            t.change(use.result, "callee", "other")
            t.reject([(b.d.hir, "argument", [])], "written position")
        else:
            _, _, _, k, n, z = indexed(b, w)
            t.change(k, "callee", "std::ops::Index::index")
            t.change(z, "place", dict(local=1, projection=[]))
            t.reject([(b.d.hir, "operation", [])], "index")
    elif h in b.d.temp_bindings:
        drop = only(k for k in b.kind["DropSite"] if b.events[k]["place"] == b.events[w]["place"])
        t.change(drop, "replace", True)
        t.change(drop, "glue", False)
    else:
        n = sole(b, w)
        z = only(b.peers(b.events[n]["at"], "Assignment"))
        t.change(n, "move_out", [])
        t.change(n, "type", "Other")
        t.reject([(b.d.hir, "member_expr" if b.events[z].get("aggregate") else "operation", [])], "recipient")
        if b.events[z].get("aggregate"):
            t.change(n, "ordinal", 0)
        else:
            t.change(z, "op", "Ref")
            t.reject([(b.d.hir, "use", [])], "written place")
            for k in b.peers(b.events[z]["at"], "ReferentWrite"):
                t.change(z, "place", dict(local=b.events[k]["place"]["local"], projection=[]))
    return t


f = "try_reassign_1151"
check(f, 7, 1)
check(f, 9, 4).wording("p.f", "p.g", 2)
check(f, 10, 10)
check(f, 11, 3).wording("*w", "*u", 2)
check(f, 12, 4)
check(f, 13, 3).wording("pair.1", "pair.0", 3)
check("exit_maybe_moved_1194", 5, 11)
check("exit_maybe_moved_1194", 10, 14)
check("call_arg_before_try_1195", 10, 4)
check("call_arg_before_try_1195", 10, 36)
check("call_arg_before_try_1195", 10, 69)
summary()
