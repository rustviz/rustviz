"""Callable moves and their results have different arrow destinations."""
from observe_case import Trial, only, replace, summary
from rv3_link_once_returns import once_returns, route


def check(f, o, i):
    t = Trial(once_returns, f, o, i)
    d, b = t.d, t.b
    c, l, via = route(b, i)
    n, a, recv, pack, arg, origin = via
    ids, refs, _ = t.claim
    assert ids == (i,) and len(refs) == 4
    for h, (pos, *ranges) in enumerate(refs):
        t.detach(h)
        mark = d.marks[pos]
        for prop, value in [("role", "title"), ("symbols", ("other", "caller")), ("end", 9999)]:
            t.reject([(d.marks, pos, replace(mark, **{prop: value}))], prop)
        for style, (j, size) in enumerate(ranges):
            for _, words in b.by_target[pos].words[style][j:j+size]:
                texts = list(mark.words)
                texts[style] = texts[style].replace(words, "Something else.")
                t.reject([(d.marks, pos, replace(mark, words=texts))], "wording " + str(style))
    result, move = [d.marks[r[0]] for r in refs[:2]]
    t.reject([(d.marks, refs[0][0], replace(result, symbols=move.symbols))], "swap destinations")
    t.reject([(d.marks, refs[0][0], replace(result, endpoints=(result.endpoints[0], result.endpoints[0])))],
             "not the caller")
    h = result.endpoints[0]
    key = b.binding(result, h)
    for token in (c.written[6:8], (key.start, key.stop)):
        t.reject([(d.tokens, h, d.tokens[h] - {token})], "code token")
    for what in ("use", "application"):
        t.reject([(d.hir, what, [])], what)
    t.change(i, "type", "Other")
    t.change(i, "successor", None)
    t.change(i, "callable", "Fn")
    t.change(i, "callee", "other")
    t.change(i, "place", b.events[n]["place"])
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(a, "op", "Cast")
    t.change(recv, "move_out", [])
    t.change(recv, "ordinal", 3)
    t.change(pack, "aggregate", dict(kind="tuple", arity=1, constants=[0]))
    t.change(pack, "unit", False)
    t.change(arg, "move_out", [])
    t.change(arg, "ordinal", 3)
    t.change(arg, "copy_type", False)
    t.change(origin, "place", b.events[recv]["place"])


for item in [
    ("rv3_issues/1622_run_move_closure_returns_capture", 3, 4),
    ("edition2024/rv3_1955_closure_join", 3, 4),
    ("known_bugs/1623_fn_once_param_call", 3, 4),
    ("combos/closure_body_matches_captured_enum_with_or_pat", 3, 16),
    ("rv3_closure_review", 13, 6),
    ("rv3_call_relationships", 8, 8),
]:
    check(*item)
summary()
