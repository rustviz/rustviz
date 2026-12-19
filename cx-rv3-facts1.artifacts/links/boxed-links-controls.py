"""The selected branch, cursor, argument and the fields of the record."""
from observe_case import Trial, only, replace, summary
from rv3_link_boxed_links import boxed_links, record
from rv3_paths import outcomes


def check(f, owner, i):
    trial = Trial(boxed_links, f, owner, i)
    b, d = trial.b, trial.d
    c, j, shape, steps = record(b, i)
    ids, hits, _ = trial.claim
    support = b.placements[only(b.reasons[i])]["via"]
    for h, (pos, *bounds) in enumerate(hits):
        trial.detach(h)
        m = d.marks[pos]
        for key, val in [("end", 9999), ("role", "title"), ("symbols", ("other", "")),
                         ("handle", "absent"), ("endpoints", ("absent", None))]:
            trial.reject([(d.marks, pos, replace(m, **{key: val}))], key)
        for style, (start, size) in enumerate(bounds):
            seq = b.by_target[pos].words[style]
            words = list(m.words)
            for cue, text in seq[start:start+size]:
                if cue:
                    words[style] = m.words[style].replace(cue, "On this path, ")
                    trial.reject([(d.marks, pos, replace(m, words=words))], "path " + str(style))
                words[style] = m.words[style].replace(text, "Another value.")
                trial.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
    for key in ("operation", "application", "argument", "product_expr", "member_expr", "use"):
        if key == "operation" and f.startswith("combos/"):
            continue
        trial.reject([(d.hir, key, [])], key)
    fields = shape["fields"]
    trial.change(i, "aggregate", dict(shape, fields=[fields[1], fields[0], *fields[2:]]))
    trial.change(i, "aggregate", dict(shape, destructor=True))
    trial.change(i, "aggregate", dict(shape, variant=1))
    trial.reject([(c.block, "callee", "other")], "callee")
    trial.reject([(c.block["arguments"][0], "span", [0, 1])], "argument span")
    first, second = [only(e for e in b.raw["events"] if e == b.events[q]) for _, q, _ in steps[:2]]
    trial.reject([(first, "ordinal", 1), (second, "ordinal", 0)], "exchanged fields")
    trial.change(j, "move_out", [])
    trial.change(c.result, "successor", [0, 0])
    trial.change(c.result, "type", "Box<U>")
    for n in set([*ids, *support]):
        e = b.events[n]
        if e["k"] == "Move":
            trial.change(n, "move_out", [])
            trial.change(n, "copy_type", not e["copy_type"])
            trial.change(n, "ordinal", 7)
        if e["k"] == "Copy":
            trial.change(n, "copy_type", False)
            trial.change(n, "type", "Other")
        if s := e.get("aggregate"):
            trial.change(n, "aggregate", dict(s, arity=6))
            if s["kind"] == "enum":
                trial.change(n, "aggregate", dict(s, name="Other"))
                trial.change(n, "aggregate", dict(s, variant=1-s["variant"]))
        if e["k"] == "DropSite":
            trial.change(n, "replace", False)
            trial.change(n, "normal", [0, 0])
        if e["k"] == "RuntimeDrop":
            run = only(z for z in b.raw["runtime"] if z["runtime"] == e["runtime"])
            trial.reject([(run, "cleanup", True)], "runtime cleanup")
        if e["k"] == "ReferentWrite":
            put = only(b.peers(e["at"], "Assignment"))
            trial.change(put, "place", dict(e["place"], projection=[]))
        if e["k"] == "ReferenceLastUse":
            trial.change(n, "also_defines", True)
    if f.startswith("combos/"):
        trial.reject([(d.hir, "literal", [])], "string literal")
        trial.reject([(d.hir, "initializer", [])], "binding")
        fresh = steps[0][0]
        trial.change(fresh, "type", "Customer")
        trial.change(fresh, "successor", [0, 0])
        trial.change(fresh, "callee", "other")
        glyphs = [(d.marks, k, replace(m, hit=None)) for k, m in enumerate(d.marks)
                  if m.role == "fn" and m.line == c.written[2] and m.hit and m.symbols[0] == c.target()]
        trial.reject(glyphs, "missing return glyph")
    else:
        _, _, test, to, q = only(outcomes(b, b.events[i]["at"][0]))
        trial.change(q, "input", None)
        trial.change(q, "variants", [])
        branch = b.blocks[test]
        trial.reject([(branch, "tested", None)], "test")
        trial.reject([(d.hir, "cycle", [])], "loop")
        if f.startswith("vfix2_loop"):
            for k in ("leg", "jump", "break"):
                trial.reject([(d.hir, k, [])], k)
            trial.reject([(branch, "switch", [["1", to], ["0", test]])], "swapped arms")
        else:
            trial.reject([(d.hir, "while_pattern", [])], "loop pattern")
            trial.reject([(branch, "otherwise", test)], "wrong exit")
        mark = d.marks[hits[1][0]]
        trial.reject([(d.tokens, mark.handle, set())], "function token")


for case in [("vfix2_tree_insert_cursor", 7, 47),
             ("vfix2_list_append_cursor", 6, 27),
             ("vfix2_loop_cursor_insert", 7, 13),
             ("combos/bst_rotate_reinit_moved_child", 14, 19),
             ("combos/list_node_option_box_drain", 13, 15)]:
    check(*case)
summary()
