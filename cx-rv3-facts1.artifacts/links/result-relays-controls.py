"""Every inner input must precede the nested result on its actual pointer."""
from observe_case import Trial, only, replace, summary
from rv3_link_result_relays import call, inputs, receiver, result_relays, sole


def change(x, t, style, words, why):
    m = x.d.marks[t.target]
    both = list(m.words)
    both[style] = " ".join(p + text for p, text in words)
    x.reject([(x.d.marks, t.target, replace(m, words=both))], why + str(style))


def carriers(x):
    b, d = x.b, x.d
    seen = set()
    for pos, (target, *bounds) in enumerate(x.claim[1]):
        t = b.by_target[target]
        m = d.marks[target]
        if target not in seen:
            seen.add(target)
            x.detach(pos)
            for attr, value in [("symbols", ("other", "")), ("role", "line"),
                                ("endpoints", ("other", None)), ("end", m.line + 1)]:
                x.reject([(d.marks, target, replace(m, **{attr: value}))], attr)
            if m.binding:
                key = t.m.binding
                span = (key.start, key.stop)
                x.reject([(d.tokens, m.handle, d.tokens[m.handle] - {span})], "declaration link")
        for s, (start, width) in enumerate(bounds):
            seq = t.words[s]
            assert " ".join(p + text for p, text in seq) == m.words[s]
            for j in range(start, start + width):
                change(x, t, s, seq[:j] + [("", "Other event.")] + seq[j+1:], "words ")
                if seq[j][0]:
                    change(x, t, s, seq[:j] + [("On this path, ", seq[j][1])] + seq[j+1:], "path ")
            if width > 1:
                for j in range(start, start + width - 1):
                    change(x, t, s, seq[:j] + seq[j:j+2][::-1] + seq[j+2:], "swap ")
                change(x, t, s, seq[:1] + [("", "Other event.")] + seq[1:], "interloper ")


def check(f, o, i):
    x = Trial(result_relays, f, o, i)
    carriers(x)
    b = x.b
    inner = call(b, i)
    outer, via, _ = receiver(b, inner)
    parts = inputs(b, inner)
    assert set(x.claim[0]) == ({i} if len(via) == 3 else {i, via[0]})
    for h in ("application", "argument", "use", "address"):
        x.reject([(x.d.hir, h, [])], h)
        x.reject([(x.d.hir, h, x.d.hir[h] * 2)], "duplicate " + h)
    for c in [inner, outer]:
        x.change(c.result, "callee", "other")
        x.change(c.result, "successor", [0, 0])
        x.change(c.result, "arity", 99)
        raw = only(r for r in x.d.bodies.values() if r["name"] == c.block["callee"])
        for pos in c.args:
            binding = only(v for v in raw["vars"][pos]["names"] if not v["place"]["projection"])
            x.reject([(binding, "name", "other")], "formal")
        for m in c.args.values():
            x.change(m, "move_out", [])
            x.change(m, "ordinal", 5)
            x.change(m, "copy_type", False)
            x.change(m, "type", "&Other")
    x.change(i, "type", "&Other")
    for l, steps, token, _ in parts:
        first, origin, second, stage, _ = steps
        x.change(first, "kind", "other")
        x.change(origin, "op", "Use")
        x.change(second, "place", dict(local=l, projection=[]))
        x.change(stage, "auto_ref", False)
        x.reject([(b.raw["loans"][b.events[first]["loan"]], "place",
                   dict(local=0, projection=[]))], "address loan")
    if len(via) == 3:
        j, stage, _ = via
        x.change(j, "place", dict(local=0, projection=[]))
        x.change(j, "kind", "other")
        x.change(stage, "auto_ref", False)
        x.reject([(b.raw["inferred"], str(b.events[j]["region"]), "")], "result region")
    if b.by_target[x.claim[1][-1][0]].m.role == "fn":
        x.reject([(x.d.hir, "question", [])], "missing question")
        x.reject([(x.d.hir, "initializer", [])], "question initializer")
        op = call(b, sole(b, outer.result, {"Move"}))
        x.change(op.result, "callee", "other")
        x.change(op.args[1], "ordinal", 2)
    else:
        for l, _, token, _ in parts:
            m = only(t.m for t in b.participants[l] if t.m.line == inner.written[2] and t.m.role == "call")
            x.reject([(x.d.tokens, m.handle, x.d.tokens[m.handle] - {token})], "use token")
    return x


f = "edition2024/rv3_1969_00016"
check(f, 19, 209).wording("b in longest", "a in longest", 0)
check(f, 19, 377).wording("_t in take_gen", "_x in take_gen", 0)
check("edition2024/rv3_1969_00030", 15, 253)
check("edition2024/rv3_1969_00108", 9, 91).change(104, "successor", [0, 0])
check("edition2024/progen_1906_2711_remaining_02", 10, 44)
check("issue_1909_forwarded_origin", 9, 24)
check("borrow_wording_1909", 11, 53)
x = Trial(result_relays, "match_guard_temporary_1167", 5, 20)
assert x.claim[0] == (17, 21, 20)
carriers(x)
for pos in (0, 2):
    target = x.b.by_target[x.claim[1][pos][0]]
    for s, (start, _) in enumerate(x.claim[1][pos][1:]):
        seq = target.words[s]
        change(x, target, s, seq[:start] + seq[start:start+2][::-1] + seq[start+2:], "result before borrow ")
for h in ("use", "guard", "binding", "application", "argument"):
    x.reject([(x.d.hir, h, [])], h)
for n in (20, 28):
    x.change(n, "callee", "other")
    x.change(n, "successor", [0, 0])
for n in (21, 29):
    x.change(n, "move_out", [])
    x.change(n, "ordinal", 2)
    x.change(n, "copy_type", False)
for n in (13, 24):
    x.change(n, "place", dict(local=5, projection=[]))
    x.change(n, "kind", "other")
x.change(17, "op", "Use")
x.change(17, "type", "&str")
x.change(27, "auto_ref", False)
x.reject([(x.b.v[6], "guard_ref", False)], "guard slot")
x.reject([(x.b.v[5], "ty", "&str")], "source type")
summary()
