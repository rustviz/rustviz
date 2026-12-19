"""Verify a real scalar test at a scrutinee, including both tuple positions."""
from observe_case import Trial, only, replace, summary
from rv3_link_pattern_tests import access_name, pattern_tests, switch


def check(file, o, n):
    t = Trial(pattern_tests, file, o, n)
    b = t.b
    d = b.d
    e = b.events[n]
    l = e["place"]["local"]
    use = switch(b, n)
    assert t.claim[0] == (n,) and len(t.claim[1]) == 1
    t.detach(0)
    target = t.claim[1][0][0]
    m = d.marks[target]
    name = access_name(b, n, b.by_target[target].m)
    for attr, val in [("end", 9999), ("endpoints", ("other", None)), ("role", "line"),
                      ("symbols", ("other", ""))]:
        t.reject([(d.marks, target, replace(m, **{attr: val}))], attr)
    text = list(m.words)
    text[0] = text[0].replace("It doesn’t move it.", "It moves it.")
    t.reject([(d.marks, target, replace(m, words=text))], "loss")
    t.wording("This test copies", "This test moves", 0)
    t.wording("copies " + name, "copies something", 0)
    key = b.by_target[target].m.binding
    tag = only(h for h, col in d.columns.items() if col == key.name and b.binding(m, h) == key)
    for token in [(key.start, key.stop), use[:2]]:
        t.reject([(d.tokens, tag, d.tokens[tag] - {token})], "code link")
    t.reject([(d.hir["use"], d.hir["use"].index(use), (*use[:5], 2, 3, *use[7:]))], "definition")
    t.reject([(d.hir, "match" if b.source(n).startswith("match ") else "test", [])], "source test")
    block = b.blocks[e["at"][0]]
    t.reject([(block, "tested", dict(local=l, projection=[]))], "tested place")
    t.reject([(block, "switch", [])], "missing outcomes")
    t.reject([(block, "otherwise", 99999)], "wrong successor")
    t.reject([(b.v[l], "ty", "bool")], "container")
    t.change(n, "place", dict(local=l, projection=[]))
    t.change(n, "copy_type", False)
    t.change(n, "ordinal", 1)
    t.change(n, "fields", ["wrong"])
    t.change(n, "type", "Other")
    t.change(n, "op", "Use")
    return t


a = "aggregate_hold_end_1941"
check(a, 20, 3).wording("value.1", "value.0", 0)
check(a, 20, 4).wording("value.0", "value.1", 0)
check("or_pattern_different_places_copy", 3, 1)
check("or_pattern_let_different_places_copy", 3, 5)
check("known_bugs/1653_or_pattern_unreachable", 6, 7)
check("box_payload_whole_move_898", 4, 6)
check("box_partial_move_match_892", 6, 156)
check("ref_pattern_whole_880", 3, 1)
check("combos/or_pat_inside_at_binding_copy_vs_ref", 3, 1)
summary()
