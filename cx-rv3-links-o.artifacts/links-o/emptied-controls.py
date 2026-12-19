"""Change the pre-write cut, elaboration, payload, receiver, new value and heading."""
from observe_case import Trial, only, replace, summary
from rv3_link_o_emptied import history, receipts, run, writer
from rv3_words import clauses


def check(program, k, i, kind, subject, guard=None, maker=None):
    x = Trial(run, program, k, i, expect="no replacement destructor after moves from " + kind)
    b = x.b
    e = b.events[i]
    p = e["place"]
    a = writer(b, i)
    w = b.events[a]
    _, old = history(b, i, a)
    hit, extra = only(receipts(b, i, a))
    pos = hit[0]
    m = b.by_target[pos].m
    wrong = dict(local=0, projection=[])
    x.detach(0)
    x.wording("destructor", "constructor", 0)
    x.wording("for " + subject, "for another", 0)
    if guard:
        x.wording(guard, "When X", 0)
        x.wording(guard, "On this path", 0)
    if maker:
        x.wording(maker, "another", 0)
    for key, val in (("end", m.line + 1), ("endpoints", m.endpoints[::-1]), ("role", "arrow")):
        x.reject([(x.d.marks, pos, replace(m, **{key: val}))], key)
    for style, (start, length) in enumerate(hit[1:]):
        assert length == 2
        parts = list(clauses(m.words[style]))
        pair = parts[start:start + 2]
        for replacement in (pair[:1], pair[1:], pair[::-1], pair + pair[1:], ["When X, " + pair[0], pair[1]]):
            words = list(m.words)
            words[style] = " ".join(parts[:start] + replacement + parts[start + 2:])
            x.reject([(x.d.marks, pos, replace(m, words=words))], "occurrence " + str(style))
    x.change(i, "normal", [e["normal"][0], 1])
    for flag in ("drop_live", "tracked", "replace", "glue"):
        x.change(i, flag, False)
    x.change(i, "glue_paths", [])
    x.change(i, "absent", [])
    x.change(i, "initialized", [] if e["initialized"] else [p])
    if e["arrivals"]:
        x.change(i, "arrivals", [])
        other = [dict(item, whole=True) for item in e["arrivals"]]
        x.change(i, "arrivals", other)
    x.change(a, "place", wrong)
    x.change(a, "successor", [2, 0])
    x.change(a, "repr", dict(w["repr"], glue=False))
    x.change(a, "type", "i32")
    if w["fields"]:
        x.change(a, "fields", ["other"])
        x.reject([(b.d.hir, "field", [])], "no field syntax")
    for what in ("binding", "definition", "use", "operation"):
        x.reject([(b.d.hir, what, [])], "no " + what)
    x.reject([(b.site(i), "callsite", [0, 1])], "other site")
    x.reject([(b.site(i), "macros", [[1, "other"]])], "macro")
    x.reject([(b.site(a), "span", [0, 1])], "other write")
    x.reject([(b.blocks[e["at"][0]], "real", False)], "imaginary drop")
    x.reject([(b.blocks[e["normal"][0]], "cleanup", True)], "cleanup write")
    for op in ("call", "drop", "box"):
        fake = dict(at=e["at"], bb=90001, cleanup=False, op=op, targets=[])
        x.reject([(x.raw, "runtime_graph", [*x.raw["runtime_graph"], fake])], "unexpected " + op)
    move = only(j for j in old if b.events[j].get("move_out") and b.events[j]["place"]["local"] == p["local"])
    assert move is not None
    for attr, val in (("move_out", []), ("type", "i32"), ("copy_type", True), ("op", "Call"),
                      ("fields", ["wrong"]), ("place", wrong)):
        x.change(move, attr, val)
    if kind == "variant":
        discr = only(j for j in old if b.events[j].get("op") == "Discriminant")
        assert discr is not None
        x.change(discr, "input", wrong)
        table = b.events[discr]["variants"]
        for field, value in (("name", "Other"), ("glue", []), ("parts", []), ("destructor", True), ("tag", "0")):
            x.change(discr, "variants", [table[0], dict(table[1], **{field: value})])
        x.change(discr, "variants", [dict(table[0], empty=False), table[1]])
    if len(extra) == 2:
        origin, op = extra
        x.change(origin, "type", "i32")
        x.change(op, "move_out", [])
        x.reject([(b.site(origin), "callsite", [2, 4])], "other RHS")
    elif extra:
        src, store, op = extra
        x.change(src, "place", wrong)
        x.change(store, "op", "Ref")
        x.change(op, "move_out", [])
    return x


pair = "box_payload_reassign_893"
check(pair, 7, 9, "tuple", "*bm")
check(pair, 7, 168, "tuple", "*b3")
check("issue_1909_review_drop", 3, 3, "place", "*b")
check("or_pattern_let_different_fields_reassign", 6, 54, "place", "p.a", maker="String::from")
check("or_pattern_let_reassign_holds", 6, 63, "place", "p.a", maker="Option")
check("combos/partial_move_and_reinit_through_nested_box", 6, 6, "place", "bb.a", maker="fresh")
check("combos/partial_move_one_arm_reinit_restores_whole_struct", 6, 8, "place", "p.a", "When swap is true", "String::from")
check("combos/reinit_moved_field_before_continue_outer", 6, 136, "place", "p.a", "On each pass", "format!")
check("combos/reinit_moved_field_skips_drop_unlike_overwrite", 11, 4, "place", "p.a", maker="Guard")
check("rv3_facts_review_1833", 34, 23, "place", "t.1", "When c is true", "String::new")
cases = "edition2024/let_chain_join_before_if_1460"
check(cases, 6, 31, "variant", "a", "When c is true", "Option")
check(cases, 9, 39, "variant", "b", "In the else branch", "Option")
check(cases, 11, 80, "variant", "e", "When c is true and c is true", "Option")
check("cursor_take_2023", 6, 30, "variant", "cur", "On each pass", "take")
check("combos/bst_rotate_reinit_moved_child", 13, 18, "variant", "root.left", "When matching Node then Some")
check("combos/option_box_let_else_pop_and_reinit", 9, 16, "variant", "st.top", "When Rust matches Some")
summary()
