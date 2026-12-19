"""Damage a specific field, call or conditional initializer."""
from observe_case import Trial, only, replace, summary
from rv3_link_conditional_members import call, conditional_members, logo


def check(f, o, n):
    t = Trial(conditional_members, f, o, n)
    b, d = t.b, t.d
    _, j = t.claim[0]
    i = only(b.peers(b.events[j]["at"], "Assignment"))
    c = call(b, n)
    for a, (pos, *refs) in enumerate(t.claim[1]):
        m = d.marks[pos]
        t.detach(a)
        t.reject([(d.marks, pos, replace(m, role="title"))], "role")
        t.reject([(d.marks, pos, replace(m, end=99999))], "extent")
        t.reject([(d.marks, pos, replace(m, symbols=("other", "")))], "wrong link")
        for style, (k, size) in enumerate(refs):
            for head, word in b.by_target[pos].words[style][k:k+size]:
                for label, text in [("effect", head+"Changed."), ("path", "On this path, "+word)]:
                    words = list(m.words)
                    words[style] = words[style].replace(head+word, text)
                    t.reject([(d.marks, pos, replace(m, words=words))], label+" "+str(style))
    glyph = only(u for u in b.lines[m.line] if u.m.endpoints == (None, m.handle) and logo(c, u.m)).m
    t.reject([(d.tokens, glyph.handle, d.tokens[glyph.handle]-{c.written[6:8]})], "call token")
    host = only(u.m.handle for u in b.participants[m.binding.local] if u.m.role == "dot"
                and u.m.line == m.line and u.m.column == m.binding.name)
    t.reject([(d.tokens, host, d.tokens[host]-{(m.binding.start, m.binding.stop)})], "let token")
    if m.line == m.binding.line:
        t.reject([(d.tokens, m.handle, set())], "field token")
        t.reject([(d.hir, "member_expr", [])], "written field")
    else:
        t.reject([(d.hir, "argument", [])], "constructor argument")
        t.reject([(d.decls, m.binding, (0, 0, 0, 0))], "wrong close")
    for prop in ("leg", "initializer", "member", "definition", "application"):
        t.reject([(d.hir, prop, [])], "absent "+prop)
        t.reject([(d.hir, prop, d.hir[prop]*2)], "duplicate "+prop)
    t.change(n, "callee", "other")
    t.change(n, "arity", 9)
    t.change(n, "type", "Other")
    t.change(j, "ordinal", 1-b.events[j]["ordinal"])
    t.change(j, "copy_type", True)
    t.change(j, "move_out", [])
    t.change(j, "type", "Other")
    t.change(i, "op", "Use")
    s = only(e for e in t.raw["events"] if e == b.events[i])["aggregate"]
    t.reject([(s, "fields", s["fields"][::-1])], "reversed members")
    t.reject([(s, "constants", [b.events[j]["ordinal"]])], "constant")


for i in (4, 5, 18, 19):
    check("rv3_facts_review_1850", 17, i)
check("edition2024/dead_else_review_1873", 25, 12)
summary()
