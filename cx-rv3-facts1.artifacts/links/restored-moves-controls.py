"""A later restoration must be the first whole store after this loss."""
from observe_case import Trial, only, replace, summary
from rv3_link_restored_moves import passage, restored_moves, writes


def check(f, owner, i):
    t = Trial(restored_moves, f, owner, i)
    b, d = t.b, t.d
    n, a, l, c = passage(b, i)
    assert t.claim[0] == (n, i, a)
    for j, (pos, *spans) in enumerate(t.claim[1]):
        m = d.marks[pos]
        if j != 2:
            t.detach(j)
            t.reject([(d.marks, pos, replace(m, role="title"))], "role")
            t.reject([(d.marks, pos, replace(m, end=99999))], "extent")
        for style, (k, size) in enumerate(spans):
            for head, word in b.by_target[pos].words[style][k:k+size]:
                for label, new in [("words", "Changed."), ("path", "On this path, "+word)]:
                    words = list(m.words)
                    words[style] = words[style].replace(head+word, new)
                    t.reject([(d.marks, pos, replace(m, words=words))], label+" "+str(style))
    v, drop, w, arg = only(writes(b, n, c, m))
    for span in ((m.binding.start, m.binding.stop), tuple(b.site(n)["span"]), tuple(b.site(w)["span"])):
        t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{span})], "lost token")
    for x in ("application", "stmt", "argument", "use", "operation"):
        t.reject([(d.hir, x, [])], "absent "+x)
        t.reject([(d.hir, x, d.hir[x]*2)], "duplicate "+x)
    t.change(n, "copy_type", True)
    t.change(n, "move_out", [])
    t.change(i, "type", "Other")
    t.change(a, "move_out", [])
    t.change(a, "ordinal", 2)
    t.change(drop, "tracked", False)
    t.change(drop, "replace", False)
    t.change(drop, "absent", [])
    t.change(drop, "drop_live", True)
    t.change(drop, "normal", [0, 0])
    t.change(v, "type", "Other")
    t.change(w, "type", "Other")
    t.change(arg, "copy_type", True)
    t.change(arg, "move_out", [])
    if b.events[v]["k"] == "Assignment":
        s = only(e for e in t.raw["events"] if e == b.events[v])["aggregate"]
        t.reject([(s, "arity", 2)], "wrong constructor")
        t.reject([(d.hir, "address", [])], "missing input")
    if "After the first reassignment" in m.words[0]:
        t.wording("second reassignment", "first reassignment", 0)


check("known_bugs/1645_move_then_two_reassigns", 3, 1)
check("straight_display_windows_1966", 6, 1)
check("rv3_1916_drop_holder_one_line", 9, 25)
summary()
