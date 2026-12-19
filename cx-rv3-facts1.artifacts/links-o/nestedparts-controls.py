"""Mutate a nested path, a runtime node, or either coordinated caption."""
from observe_case import Trial, only, replace, summary
from rv3_departures import routes
from rv3_link_o_nestedparts import run, transferred
from rv3_words import clauses


def check(program, owner, site, n, cue=None):
    x = Trial(run, program, owner, n, expect="ordered drops of nested product parts")
    b = x.b
    indices, hits, _ = x.claim
    assert indices[0] == site and len(indices) == 3
    assert all(b.reasons[j] == b.reasons[site] for j in indices)
    pos, *spans = hits[0]
    m = b.by_target[pos].m
    for q, (j, *_) in enumerate(hits):
        x.detach(q)
        mark = b.by_target[j].m
        for attr, v in (("role", "arrow"), ("endpoints", mark.endpoints[::-1]), ("end", mark.line + 1)):
            x.reject([(x.d.marks, j, replace(mark, **{attr: v}))], attr)
        if cue:
            x.wording(cue, "When another test holds", q)
            x.wording(cue, "On this path", q)
    for style, (j, size) in enumerate(spans):
        assert size == 2
        src = list(clauses(m.words[style]))
        first, second = src[j:j + size]
        prefix, parts = first.split("Rust drops ")
        left, right = parts[:-1].split(" and ")
        swapped = prefix + "Rust drops " + right + " and " + left + "."
        for new in ([second], [first], [second, first], [swapped, second], [first, second, second],
                    [first, "On this path, " + second]):
            words = list(m.words)
            words[style] = " ".join(src[:j] + new + src[j + size:])
            x.reject([(x.d.marks, pos, replace(m, words=words))], "caption order " + str(style))
    x.wording("was moved out", "was borrowed", 0)
    x.wording("Rust drops", "Rust keeps", 0)
    h = x.d.hir
    for attr in ("definition", "binding"):
        x.reject([(h, attr, [])], attr)
        x.reject([(h, attr, h[attr] * 2)], attr + " duplicated")
    e = b.events[site]
    l = e["place"]["local"]
    for slot in e["absent"]:
        move = transferred(b, site, slot)
        x.change(move, "move_out", [])
        x.change(move, "copy_type", True)
        x.change(move, "fields", ["other"])
        x.change(move, "place", b.events[indices[1]]["place"])
        x.reject([(b.site(move), "macros", ["macro!"])], "macro move")
        x.reject([(b.site(move), "callsite", [0, 1])], "remapped move")
        tail = slot["projection"][-1]
        if "constant_index" in tail:
            x.wording("[1]", "[0]", 0)
            x.change(move, "type", "Other")
            for attr, val in (("from_end", True), ("min_length", 3), ("offset", 1)):
                alt = dict(constant_index=dict(tail["constant_index"], **{attr: val}))
                x.reject([(slot["projection"], 1, alt), (b.events[move]["place"]["projection"], 1, alt)],
                         "moved index " + attr)
    for attr in ("initialized", "absent", "arrivals", "glue_paths", "normal"):
        x.change(site, attr, [])
    for attr in ("glue", "tracked", "drop_live"):
        x.change(site, attr, False)
    x.change(site, "replace", True)
    x.reject([(e["arrivals"][0], "whole", True)], "whole input")
    x.reject([(e["arrivals"][0], "parts", [])], "no field state")
    x.reject([(b.v[l], "product_fields", 1)], "truncated product")
    x.reject([(b.blocks[e["at"][0]], "real", False)], "imaginary")
    x.reject([(b.site(site), "macros", ["m!"])], "macro site")
    graph = {q["bb"]: q for q in b.raw["runtime_graph"]}
    for j in indices[1:]:
        r = b.events[j]
        raw = only(o for o in b.raw["runtime"] if o["runtime"] == r["runtime"])
        node = graph[r["runtime"][0]]
        for attr, val in (("op", "goto"), ("targets", []), ("cleanup", True), ("dispatch", {"local": 9})):
            x.reject([(node, attr, val)], "graph " + attr)
        for key, val in (("glue", False), ("place", e["absent"][0]), ("fields", ["other"]),
                         ("guard", {"flag": 499}), ("variant_gate", {"variant": 1})):
            x.reject([(raw, key, val)], "retained " + key)
        part = raw["place"]["projection"][-1]
        if "subslice" in part:
            for attr, val in (("from_end", True), ("from", 0), ("to", 3)):
                x.reject([(part["subslice"], attr, val)], "retained " + attr)
            x.reject([(raw, "type", "[Other; 1]")], "array element type")
    if len(hits) == 2:
        x.wording("destructor", "initializer", 1)
        x.wording("p.q", "p.z", 1)
        x.wording("*p.q", "p.q", 0)
        node = only(q for q in graph.values() if q["at"] == e["at"] and q["box"] and not q["cleanup"])
        for key, val in (("op", "goto"), ("targets", []), ("cleanup", True)):
            x.reject([(node, key, val)], "Box call " + key)
        for key, val in (("method", "other::drop"), ("receiver", l), ("place", e["place"]),
                         ("pointer", {"path": []}), ("borrow", [999, 0])):
            x.reject([(node["box"], key, val)], "Box " + key)
    dep = only(routes(b.d, b.raw).origins(e["at"]))
    if dep and dep.residual:
        for key in ("callee", "lang"):
            x.reject([(b.blocks[dep.write[0]], key, "other")], "residual " + key)
        branch = only(bb for bb in b.blocks if bb.get("lang") == "TryBranch")
        x.reject([(branch, "lang", None)], "Try branch")


inner = "known_bugs/1711_struct_inner_moves"
check("early_return_field_1141", 15, 19, 19, "When c is true")
check("known_bugs/1595_struct_arm_parts_moved", 43, 17, 28)
check(inner, 8, 12, 12)
check(inner, 8, 12, 20)
check(inner, 11, 39, 63, "When ? succeeds")
check(inner, 11, 44, 44, "When ? takes the early exit")
check(inner, 11, 44, 57, "When ? takes the early exit")
check("rv3_issues/1711_struct_array_elem_and_box_content_moved", 8, 12, 22)
check("rv3_table_titles_1848", 20, 71, 81)
check("struct_partial_move_nested", 9, 98, 122)
summary()
