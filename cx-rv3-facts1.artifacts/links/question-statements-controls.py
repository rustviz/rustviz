"""A single standalone ?, a private success copy and a real return."""
from observe_case import Trial, only, replace, summary
from rv3_link_question_statements import alternatives, call, converted, operator, output, question_statements


def check(f, o, n):
    t = Trial(question_statements, f, o, n)
    b = t.b
    j = only(b.defs[b.events[n]["place"]["local"]])
    c, arg, i = operator(b, j)
    plus, minus, test = alternatives(b, c)
    q, tmp, r, w = output(b, c, plus)
    err, x, copy, got, sent, done = converted(b, c, plus, minus)
    seen = set()
    for a, (target, *bounds) in enumerate(t.claim[1]):
        m = b.d.marks[target]
        if target not in seen:
            seen.add(target)
            t.detach(a)
            for key, val in (("role", "title"), ("symbols", ("other", "")), ("end", m.end + 1),
                             ("handle", "different")):
                t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
        for style, (start, size) in enumerate(bounds):
            assert size == 1
            cue, text = b.by_target[target].words[style][start]
            words = list(m.words)
            words[style] = words[style].replace(cue + text, "Other event.")
            t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
    t.reject([(b.d.hir, "question", [])], "question span")
    t.reject([(b.d.hir, "stmt", [])], "statement")
    t.reject([(b.d.hir, "application", [])], "application")
    t.reject([(c.block, "lang", "other")], "branch method")
    t.reject([(b.site(j), "callsite", [1, 3])], "other expression")
    t.reject([(b.site(j), "lowering", [])], "lowering")
    t.change(arg, "ordinal", 0)
    t.change(arg, "move_out", [])
    t.change(arg, "copy_type", False)
    t.change(i, "callee", "other")
    t.change(i, "successor", [0, 0])
    t.change(i, "type", "Other")
    t.change(j, "type", "Other")
    t.change(j, "successor", [0, 0])
    for k in (q, err):
        p = b.events[k]["place"]
        tag = 1 - p["projection"][0]["downcast"]
        t.change(k, "place", dict(local=p["local"], projection=[dict(downcast=tag), dict(field=0)]))
        t.change(k, "fields", ["1"])
        t.change(k, "type", "Other")
        t.change(k, "copy_type", False)
    for k in (tmp, x, w, got):
        t.change(k, "op", "Ref")
    t.change(r, "k", "Move")
    t.change(copy, "place", dict(local=0, projection=[]))
    t.change(sent, "move_out", [])
    t.change(done, "callee", "other")
    t.change(done, "place", dict(local=1, projection=[]))
    t.reject([(call(b, done).block, "lang", "other")], "residual method")
    t.reject([(b.v[b.events[w]["place"]["local"]], "needs_drop", True)], "used resource")
    if b.events[i].get("callable"):
        t.reject([(b.d.hir, "use", [])], "closure token")
        t.change(i, "callable", "FnOnce")
        end = only(u for u in b.kind["LoanEnd"] if b.events[u]["at"] == b.events[i]["at"])
        t.change(end, "successor", [0, 0])
        t.change(call(b, i).args[1], "ordinal", 0)
    return t


f = "try_after_fnonce_call_1136"
check(f, 4, 15).wording("If the result is Err", "If the result is Ok", 2)
check(f, 6, 61).wording("three ?", "two ?", 1)
check(f, 9, 19).wording("c is true", "c is false", 2)
check(f, 11, 21)
check("known_bugs/1136_try_after_fnonce", 4, 15)
check("try_no_drop_glue_1137", 12, 187).wording("L42", "L45", 2)
check("try_partial_move_1184", 10, 18)
check("try_partial_move_1184", 10, 39).wording("one ?", "two ?", 2)
check("try_partial_move_1184", 11, 23)
check("try_partial_move_1184", 12, 14)
check("union_maybe_uninit_drops_1146", 21, 25)
check("checked_only_join_1929", 9, 15)
check("lf2_closure_never_returns", 6, 15)
summary()
