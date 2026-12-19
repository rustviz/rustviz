"""Closing destruction of an original input, including when its ref binding is live."""
from observe_case import Trial, only, replace, summary
from rv3_link_numbered import entries, pattern
from rv3_link_o_argdrops import run
from rv3_placement import locations


def check(name, owner, site, runtime, *, end=False):
    x = Trial(run, name, owner, runtime if end else site, expect="destruction of a numbered parameter")
    b = x.b
    indices, hits, _ = x.claim
    assert indices == (site, runtime) and len(hits) == 1
    assert b.reasons[site] == b.reasons[runtime]
    e, r = b.events[site], b.events[runtime]
    p = e["place"]
    a = only(b.peers([0, 0], "Parameter", p))
    slot = pattern(b, a)
    v = b.v[p["local"]]
    pos, *_ = hits[0]
    m = b.by_target[pos].m
    assert locations(b, indices, hits, via=[a], parameter_drop=a)
    assert not locations(b, indices, hits, parameter_drop=a)
    assert not locations(b, (runtime, site), hits, via=[a], parameter_drop=a)
    x.detach(0)
    x.wording("dropped", "kept", 0)
    for j in (0, 1):
        for replacement in (m.words[j].replace(str(slot[0]), "99"), "On this path, " + m.words[j],
                            m.words[j] + " " + m.words[j]):
            words = list(m.words)
            words[j] = replacement
            x.reject([(x.d.marks, pos, replace(m, words=words))], "parameter text " + str(j))
    for attr, val in (("symbols", ("other", "")), ("endpoints", (None, None)),
                      ("column", "(parameter 99)"), ("role", "line"), ("end", m.end + 1)):
        x.reject([(x.d.marks, pos, replace(m, **{attr: val}))], attr)
    x.reject([(x.d.columns, m.handle, "(parameter 99)")], "wrong header")
    x.reject([(x.d.axes, m.handle, x.d.axes[m.handle] + 5)], "displaced numbered axis")
    inputs = [h[0] for _, h in entries(b, a, slot)]
    assert inputs and pos not in inputs
    for style in (0, 1):
        edits = []
        for t in inputs:
            incoming = x.d.marks[t]
            words = list(incoming.words)
            words[style] = "The caller passes nothing."
            edits.append((x.d.marks, t, replace(incoming, words=words)))
        x.reject(edits, "incoming argument " + str(style))
    x.reject([(x.d.marks, t, replace(x.d.marks[t], hit=None)) for t in inputs], "no numbered entry")
    x.reject([(x.d.marks, t, replace(x.d.marks[t], line=999)) for t in inputs], "displaced entry")
    x.reject([(x.d.marks, t, replace(x.d.marks[t], lane="99.0")) for t in inputs], "entry lane")
    for kind in ("body", "parameter"):
        x.reject([(x.d.hir, kind, [])], "missing " + kind)
        x.reject([(x.d.hir, kind, x.d.hir[kind] * 2)], "duplicate " + kind)
    x.change(a, "place", dict(local=0, projection=[]))
    for attr in ("arg", "user", "copy_type", "ref", "needs_drop"):
        x.reject([(v, attr, not v[attr])], attr)
    x.reject([(v, "ty", "Other")], "input type")
    x.reject([(v["source"], "span", [0, 1])], "pattern")
    x.reject([(v["source"], "lowering", ["Other"])], "lowered pattern")
    for j in b.users[p["local"]]:
        if j == site:
            continue
        x.change(j, "kind", "Other")
        x.change(j, "store", p)
        x.reject([(x.d.hir, "definition", [])], "no binding definition")
        x.reject([(x.d.hir, "binding", [])], "no binding kind")
        u = b.v[b.events[j]["store"]["local"]]
        x.reject([(u, "immutable_ref", not u["immutable_ref"])], "ref kind")
    for attr in ("initialized", "glue_paths", "normal"):
        x.change(site, attr, [])
    for attr in ("glue", "tracked", "drop_live"):
        x.change(site, attr, False)
    x.change(site, "absent", [p])
    x.change(site, "replace", True)
    if e["arrivals"]:
        for attr in ("root", "any", "whole", "absent"):
            x.reject([(e["arrivals"][0], attr, not e["arrivals"][0][attr])], "arrival " + attr)
    x.reject([(b.site(site), "macros", ["macro!"])], "macro close")
    x.reject([(b.site(site), "callsite", [0, 1])], "remapped close")
    x.reject([(b.blocks[e["at"][0]], "real", False)], "imaginary edge")
    actual = only(v for v in b.raw["runtime"] if v["runtime"] == r["runtime"])
    node = only(v for v in b.raw["runtime_graph"] if v["bb"] == r["runtime"][0])
    for key, val in (("op", "goto"), ("targets", []), ("cleanup", True), ("at", [999, 0])):
        x.reject([(node, key, val)], "graph " + key)
    for key, val in (("glue", False), ("guard", {"flag": 99}), ("type", "Other"),
                     ("place", dict(local=0, projection=[])), ("variant_gate", {"variant": 3})):
        x.reject([(actual, key, val)], "destructor " + key)
    return x


check("folded_join_1966", 3, 2, 3)
check("known_bugs/1682_mixed_vec_elements", 4, 2, 3, end=True)
check("known_bugs/1689_kept_field_loans", 24, 2, 3)
check("param_ref_binding_own", 6, 13, 16, end=True)
check("param_ref_binding_own", 8, 21, 24)
check("param_ref_value_column", 3, 34, 41, end=True)
check("param_ref_value_column", 3, 36, 42)
check("unbound_param_drop_1243", 6, 7, 13)
check("unbound_param_drop_1243", 6, 8, 14, end=True)
check("unbound_param_drop_1243", 7, 4, 6, end=True)
check("unbound_param_drop_1243", 8, 4, 7)
check("rv3_review_value_arguments", 10, 6, 9, end=True)
summary()
