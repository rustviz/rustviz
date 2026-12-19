"""The contents leave. The allocation stays with the owner until its drop."""
from observe_case import Trial, only, replace, summary
from rv3_link_box_contents import box_contents, boxed
from rv3_transfers import transfers


def read(b):
    transfers(b)
    box_contents(b)


def check(f, o, n):
    t = Trial(read, f, o, n)
    b = t.b
    i = only(b.peers(b.events[n]["at"], "Assignment"))
    _, l, k = boxed(b, i)
    for ix, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(ix)
        m = b.by_target[target].m
        t.reject([(b.d.marks, target, replace(m, role="title"))], "role")
        t.reject([(b.d.marks, target, replace(m, symbols=("wrong", "")))], "symbol")
        t.reject([(b.d.marks, target, replace(m, end=m.line - 1))], "end")
        if m.lane:
            t.reject([(b.d.marks, target, replace(m, lane=""))], "erased leg")
        for style, (start, size) in enumerate(bounds):
            for j in range(start, start + size):
                cue, text = b.by_target[target].words[style][j]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Other event.")
                t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
    for key in ("definition", "use"):
        t.reject([(b.d.hir, key, [])], key)
    for v in (b.v[l], b.v[k]):
        t.reject([(v, "ty", "Token")], "type")
        t.reject([(v, "needs_drop", False)], "glue")
        t.reject([(v, "copy_type", True)], "copy place")
    t.reject([(b.site(n), "callsite", [9, 11])], "callsite")
    t.change(n, "place", dict(local=l, projection=[]))
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(n, "type", "Token")
    t.change(i, "type", "Token")
    t.change(i, "unsize_slice", True)
    t.change(i, "op", "Cast")
    m = b.by_target[t.claim[1][0][0]].m
    t.reject([(b.d.tokens, m.endpoints[0], set())], "source tokens")
    if b.root(k):
        t.reject([(b.d.hir, "initializer", [])], "initializer")
        t.reject([(b.d.tokens, m.endpoints[1], set())], "target tokens")
        t.reject([(b.v[k]["pattern"], "span", [1, 2])], "pattern span")
    else:
        for key in ("application", "argument"):
            t.reject([(b.d.hir, key, [])], key)
        j = t.claim[0][-1]
        t.change(j, "move_out", [])
        t.change(j, "copy_type", True)
        t.change(j, "ordinal", 0)
        t.change(j, "type", "Token")
        glyph = only(q for q in b.lines[m.line] if q.m.role == "fn" and q.m.endpoints == m.endpoints)
        t.reject([(b.d.tokens, glyph.m.handle, set())], "call target")
        t.reject([(b.d.marks, glyph.target, replace(glyph.m, hit=None))], "call glyph")


check("box_contents_move_string", 3, 4)
check("box_contents_maybe_moved_join_921", 6, 32)
check("box_deref_move_if_no_else_905", 4, 10)
check("box_reboxed_after_deref_move_1145", 5, 4)
check("box_payload_whole_move_898", 4, 347)
check("box_payload_whole_move_898", 4, 242)
check("rv3_issues/1814_drop_deref_box", 3, 4)
check("combos/panic_after_moving_inner_box_frees_outer_box_shell_on_unwind", 4, 3)
summary()
