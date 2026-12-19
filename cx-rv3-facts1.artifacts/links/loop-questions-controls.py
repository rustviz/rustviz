"""A definition, a selection edge and a continuous column across the loop."""
from observe_case import Trial, only, replace, summary
from rv3_link_loop_questions import alternatives, loop_questions, operator, pattern, using


def check(f, j, w):
    t = Trial(loop_questions, f, 6, w)
    b, d = t.b, t.d
    c, arg, i = operator(b, j)
    n = using(b, i)
    l = b.events[n]["place"]["local"]
    plus, minus, test = alternatives(b, c)
    r, write = t.claim[0]
    assert write == w
    for a, (pos, *refs) in enumerate(t.claim[1]):
        m = d.marks[pos]
        if a < 3:
            t.detach(a)
            t.reject([(d.marks, pos, replace(m, role="title"))], "role")
            t.reject([(d.marks, pos, replace(m, end=99999))], "extent")
            t.reject([(d.marks, pos, replace(m, endpoints=("missing", None)))], "endpoint")
            t.reject([(d.marks, pos, replace(m, symbols=("wrong", "")))], "label")
        for style, (k, size) in enumerate(refs):
            for head, word in b.by_target[pos].words[style][k:k+size]:
                for label, text in [("effect", head+"Changed."), ("path", "On this path, "+word)]:
                    words = list(m.words)
                    words[style] = words[style].replace(head+word, text)
                    t.reject([(d.marks, pos, replace(m, words=words))], label+" "+str(style))
    assert not d.tokens[m.handle]
    t.reject([(d.tokens, m.handle, {(1, 2)})], "contrary token")
    t.reject([(d.declared, m.handle, d.declared[m.handle]*2)], "reused column")
    for prop in ("cycle", "definition", "binding", "use", "lowered", "question", "stmt"):
        t.reject([(d.hir, prop, [])], "absent "+prop)
        t.reject([(d.hir, prop, d.hir[prop]*2)], "duplicate "+prop)
    start, moved, put, loan, slot, res, recv, a, nxt, discr, get, item = pattern(b, l, n)
    t.change(start, "callee", "other::into_iter")
    t.change(moved, "move_out", [])
    t.change(put, "type", "Other")
    t.change(loan, "kind", "Shared")
    t.change(slot, "auto_ref", False)
    t.change(recv, "auto_ref", False)
    activation = only(h for h in b.raw["loans"] if h["loan"] == b.events[res]["loan"])
    t.reject([(activation, "activate", [0, 0])], "activation")
    t.change(a, "move_out", [])
    t.change(nxt, "callee", "other::next")
    t.change(discr, "variants", [])
    t.change(get, "copy_type", False)
    t.change(item, "type", "Other")
    t.change(n, "copy_type", False)
    t.change(i, "op", "Ref")
    t.change(arg, "move_out", [])
    t.change(j, "callee", "other::branch")
    t.change(plus[1], "copy_type", False)
    t.change(minus[1], "place", b.events[plus[1]]["place"])
    t.change(r, "move_out", [1])
    t.change(w, "type", "Other")


check("intj_d33_pass_guard", 24, 32)
check("try_block_drops_1656", 43, 52)
summary()
