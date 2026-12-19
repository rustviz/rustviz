"""Placement on the signature and exact projections into argument bindings."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_parameter_patterns import parameters


def trial(name, owner, n, parameter):
    x = Trial(parameters, name, owner, n)
    b = x.b
    x.reject([(x.d.hir, "parameter", [])], "argument ordinal")
    x.reject([(x.d.hir, "definition", [])], "binding definition")
    p = b.events[parameter]["place"]
    x.reject([(b.v[p["local"]], "arg", False)], "not incoming")
    x.change(parameter, "place", dict(local=0, projection=[]))
    seen = set()
    for j, (target, *spans) in enumerate(x.claim[1]):
        m = x.d.marks[target]
        if target not in seen:
            seen.add(target)
            x.detach(j)
            for key, change in [("end", m.line + 1), ("role", "line"), ("endpoints", (None, None))]:
                x.reject([(x.d.marks, target, replace(m, **{key: change}))], key)
            h = m.handle or m.endpoints[1]
            x.reject([(x.d.tokens, h, set())], "missing binding token")
        for style, (start, size) in enumerate(spans):
            for k in range(start, start + size):
                cue, text = b.by_target[target].words[style][k]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Unrelated event.")
                x.reject([(x.d.marks, target, replace(m, words=words))], "style " + str(style))
    return x


def signature(name, owner, n):
    x = trial(name, owner, n, n)
    b = x.b
    v = b.v[b.events[n]["place"]["local"]]
    x.reject([(v, "ref", not v["ref"])], "reference")
    x.reject([(b.raw["source"], "span", [0, 1])], "wrong signature")
    x.reject([(x.d.hir, "body", [])], "wrong function")
    return x


def projected(name, owner, n, param, q, w):
    x = trial(name, owner, n, param)
    b = x.b
    read = b.events[q]
    var = b.v[b.events[w]["place"]["local"]]
    x.reject([(var["pattern"], "span", [1, 2])], "wrong pattern")
    x.change(w, "op", "Cast")
    x.change(w, "type", "()")
    x.change(w, "place", dict(local=0, projection=[]))
    x.change(q, "place", dict(read["place"], projection=[]))
    if read["k"] == "Borrow":
        x.change(q, "kind", "Fake")
        x.change(q, "store", dict(local=0, projection=[]))
        bank = x.raw["inferred" if read["loan"] is None else "indexed"]
        x.reject([(bank, str(read["region"]), "")], "region")
        assert not b.reasons[q]
    else:
        x.change(q, "ordinal", 1)
        x.change(q, "type", "u8")
        x.change(q, "copy_type", not read["copy_type"])
        x.change(q, "move_out", [] if read["move_out"] else [1])
    if b.events[n]["k"] == "CallerBoundary":
        x.change(n, "successor", [0, 0])
        x.change(n, "imaginary", True)
    return x


m = signature("p4_reference_segments", 17, 0)
m.wording("slot", "spare")
m.wording("mutable reference", "immutable reference")
signature("rtfix1_rt34_try_result_reborrow_param", 3, 2)
signature("nfix1_neon_p03_callee_name", 5, 4)
a = Trial(parameters, "nfix1_neon_p03_callee_name", 5, 5)
a.equivalent(0, "key receives", "val receives")
for name in ("approx_async_135", "shapes/cr_p06_async"):
    x = signature(name, 3, 0)
    x.reject([(x.b.v[1]["source"], "lowering", [])], "async lowering")
    x.reject([(x.d.bodies[5]["source"], "span", [0, 1])], "unrelated generated body")
    x.wording("s receives", "t receives")
p = "param_patterns"
a = projected(p, 6, 0, 0, 2, 1)
a.wording("argument 1", "argument 2")
a = projected(p, 6, 2, 0, 2, 1)
a.wording("first field", "second field")
a.change(2, "fields", ["1"])
a.change(2, "place", dict(local=1, projection=[dict(field=1)]))
a = projected(p, 6, 4, 0, 4, 3)
a.wording("Copy", "Move")
a = projected(p, 7, 4, 0, 1, 4)
a.wording("field 0 behind", "field 1 behind")
a.change(1, "place", dict(local=1, projection=[dict(field=0)]))
projected(p, 7, 9, 0, 5, 8)
projected(p, 8, 5, 0, 4, 3)
projected(p, 9, 2, 0, 2, 1)
projected("param_ref_binding_own", 11, 22, 1, 15, 21)
f = "pattern_fixes_1169_1181_1177"
x = projected(f, 22, 2, 0, 2, 1)
x.wording("inner.n", "inner.m")
x.change(2, "fields", ["inner", "m"])
x = projected(f, 23, 0, 0, 1, 6)
x.wording("comes from the caller", "comes from another argument")
x = projected("edition2024/opaque_fork_end_1884", 5, 1, 0, 2, 1)
x.reject([(x.d.hir, "use", [])], "resolved use token")
s = "shapes/cr_n17_slice_rest"
u = projected(s, 4, 2, 0, 2, 1)
u.change(2, "place", dict(local=1, projection=[dict(constant_index=dict(from_end=True, offset=2, min_length=3))]))
u.wording("element 2", "element 1")
r = projected(s, 6, 4, 0, 4, 3)
r.change(2, "move_out", [])
r.change(6, "move_out", [])
r.change(4, "place", dict(local=1, projection=[dict(subslice={"from": 0, "to": 3, "from_end": False})]))
r.change(45, "drop_live", False)
r.wording("1..3", "1..4")
# A duplicated reference receipt must not establish a unique assignment.
k = trial("param_ref_binding_own", 7, 0, 0)
assert not k.b.reasons[2]
summary()
