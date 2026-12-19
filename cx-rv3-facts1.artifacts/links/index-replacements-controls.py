"""Target the index, the old element, both exits and the order of all three sentences."""
from observe_case import Trial, only, replace, summary
from rv3_link_index_replacements import index_replacements, trace


def check(f, o, n):
    t = Trial(index_replacements, f, o, n)
    b, d = t.b, t.d
    q, l, ids, via = trace(b, n)
    _, a, w = ids
    drop, r, mv, maker, end, *last = via
    events, refs, _ = t.claim
    assert tuple(ids) == events and len(refs) == 2
    assert b.events[w]["k"] == "ReferentWrite"
    assert not set(via + list(q.inputs())) & set(ids)
    for h, (pos, *_) in enumerate(refs):
        t.detach(h)
        mark = d.marks[pos]
        for prop, val in [("end", 999), ("role", "title"), ("symbols", ("bad", "wrong"))]:
            t.reject([(d.marks, pos, replace(mark, **{prop: val}))], prop)
    first = refs[0][0]
    dot = d.marks[first]
    for style, seq in enumerate(b.by_target[first].words):
        for old in set(value for row in seq for value in row if value):
            edits = []
            for pos, *_ in refs:
                mark = d.marks[pos]
                words = list(mark.words)
                words[style] = words[style].replace(old, "Something else.")
                edits.append((d.marks, pos, replace(mark, words=words)))
            t.reject(edits, "both captions " + str(style))
        edits = []
        for pos, *_ in refs:
            mark = d.marks[pos]
            words = list(mark.words)
            lines = [cue+sentence for cue, sentence in seq]
            lines[0], lines[1] = lines[1], lines[0]
            words[style] = " ".join(lines)
            edits.append((d.marks, pos, replace(mark, words=words)))
        t.reject(edits, "reversed order")
    for token in (q.op[6:8], (dot.binding.start, dot.binding.stop)):
        t.reject([(d.tokens, dot.handle, d.tokens[dot.handle]-{token})], "token")
    for kind in ("use", "literal"):
        t.reject([(d.hir, kind, [])], kind)
    for kind in ("assign", "index"):
        t.reject([(d.hir, "operation", [h for h in d.hir["operation"] if h[-1] != kind])], kind)
    t.change(q.loan, "kind", "Shared")
    t.change(q.stage, "auto_ref", False)
    t.change(q.moved, "ordinal", 3)
    t.change(q.moved, "move_out", [])
    t.change(q.moved, "type", "&mut Other")
    t.change(n, "callee", "std::ops::Index::index")
    t.change(n, "successor", None)
    t.change(n, "type", "&mut Other")
    t.change(drop, "replace", False)
    t.change(drop, "normal", None)
    t.change(drop, "glue", False)
    t.change(drop, "glue_paths", [])
    runtime = only(h for h in b.raw["runtime"] if dict(h, k="RuntimeDrop") == b.events[r])
    for key, value in (("guard", [0, 1]), ("place", b.events[n]["place"]),
                       ("cleanup", True), ("glue", False), ("type", "Other")):
        t.reject([(runtime, key, value)], "runtime " + key)
    node = only(h for h in b.raw["runtime_graph"] if h["bb"] == runtime["runtime"][0])
    t.reject([(node, "op", "call")], "runtime node")
    t.change(a, "type", "X")
    t.change(a, "place", b.events[n]["place"])
    t.change(a, "op", "Cast")
    t.change(mv, "copy_type", True)
    t.change(mv, "move_out", [])
    t.change(maker, "type", "X")
    t.change(end, "imaginary", True)
    t.reject([(t.raw, "region_exits", [])], "exit")
    t.reject([(t.raw["indexed"], str(b.events[q.loan]["region"]), "")], "liveness")


for case in [
    ("assign_unmodelled_place", 8, 47),
    ("index_assign_through_ref", 4, 8),
    ("copy_write_contract_1966", 6, 59),
    ("struct_literal_moves_1143", 35, 21),
    ("element_write_in_arm", 3, 135),
    ("element_write_in_arm", 3, 152),
    ("known_bugs/1642_projected_branch_writes", 5, 105),
    ("known_bugs/1642_projected_branch_writes", 5, 126),
]:
    check(*case)
summary()
