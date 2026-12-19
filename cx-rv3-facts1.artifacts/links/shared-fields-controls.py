"""A shared field cannot inherit a parent on a different declaration row."""
from observe_case import Trial, counts, only, replace, summary
from rv3_members import members
from rv3_receipts import receipts
from rv3_transfers import using


def check(b):
    receipts(b)
    members(b)


def alternate(t, end, phrase):
    """With a valid field mapping either complete sentence can speak.

    Damage the arrow and verify the receipt on that exact field.
    Then defeat that second proof in each style as well.
    """
    marks = t.d.marks
    start = t.claim[1][0][0]
    m = marks[start]
    for style in (0, 1):
        words = list(m.words)
        assert phrase in words[style]
        words[style] = words[style].replace(phrase, "wrong")
        marks[start] = replace(m, words=words)
        try:
            b = t.read()
            refs = [b.conclusions[q] for q in b.reasons[t.index]]
            assert len(refs) == 1 and refs[0][2] == "call result in identified product component"
            assert [p[0] for p in refs[0][1]] == [end]
            counts["independent field receipt"] += 1
            r = marks[end]
            other = list(r.words)
            other[style] = other[style].replace(phrase, "wrong")
            assert other[style] != r.words[style]
            t.reject([(marks, end, replace(r, words=other))], "both carriers " + str(style))
            t.reject([(marks, end, replace(r, line=99999))], "alternate on wrong row")
            t.reject([(marks, end, replace(r, column="wrong"))], "alternate field")
        finally:
            marks[start] = m


def case(name, owner, n):
    t = Trial(check, name, owner, n)
    b = t.b
    move = b.events[n]
    i = only(b.peers(move["at"], "Assignment"))
    a = b.definition(n)
    first = b.events[a]
    arr = t.claim[1][0][0]
    edge = t.d.marks[arr]
    h = edge.endpoints[1]
    assert edge.role == "arrow" and h not in t.d.chosen
    key = t.d.shared[h, edge.line]
    assert key.local == b.events[i]["place"]["local"]
    head = only(node for node in t.d.panel.iter() if node.get("data-rv-kind") == "header"
                and node.get("data-hash") == h)
    tag = head.get("data-rv-var").partition(".")[0]
    parent = only(node for node in t.d.panel.iter() if node.get("data-rv-kind") == "header"
                  and node.get("data-rv-var") == tag)
    root = parent.get("data-hash")
    assert key == t.d.shared[root, edge.line] and len(t.d.declared[root]) > 1
    for node in (head, parent):
        for attr in ("data-hash", "data-rv-var", "data-rv-id"):
            t.reject([(node.attrib, attr, "other")], "header " + attr)
    t.reject([(t.d.tokens, root, t.d.tokens[root] - {(key.start, key.stop)})], "declaration token")
    for field in ("definition", "binding", "initializer", "member", "product_expr", "member_expr"):
        t.reject([(t.d.hir, field, [])], "missing " + field)
        t.reject([(t.d.hir, field, t.d.hir[field] * 2)], "duplicate " + field)
    dst = only(q for q in b.participants[key.local] if q.m.handle == h and q.m.role == "dot"
               and q.m.line == edge.line)
    t.detach(0)
    t.reject([(t.d.marks, arr, replace(edge, role="call"))], "role")
    for pair in (("other", edge.symbols[1]), (edge.symbols[0], "other")):
        t.reject([(t.d.marks, arr, replace(edge, symbols=pair))], "arrow symbol")
    t.reject([(t.d.columns, h, "other")], "header text")
    t.reject([(b.v[key.local]["pattern"], "span", [0, 1])], "initializer pattern")
    shape = b.events[i]["aggregate"]
    t.change(i, "aggregate", dict(shape, arity=shape["arity"] + 1))
    t.change(i, "type", "Other")
    t.change(i, "place", dict(local=0, projection=[]))
    t.change(a, "type", "Other")
    t.change(n, "move_out", [])
    t.change(n, "type", "Other")
    t.change(n, "copy_type", not move["copy_type"])
    t.change(n, "ordinal", (move["ordinal"] + 1) % shape["arity"])
    if shape["kind"] == "struct":
        t.change(i, "aggregate", dict(shape, fields=["other"] * shape["arity"]))
    if first["k"] == "CallResult":
        assert t.claim[0] == (a, n)
        glyph = only(q for q in b.lines[edge.line] if q.m.role == "fn" and q.m.endpoints == edge.endpoints)
        g = glyph.target
        for attr, value in (("role", "call"), ("hit", None), ("lane", "999.1"), ("line", 99999),
                            ("endpoints", (None, "other"))):
            t.reject([(t.d.marks, g, replace(t.d.marks[g], **{attr: value}))], "glyph " + attr)
        token = only(q[6:8] for q in t.d.hir["application"] if q[:2] == tuple(b.site(a)["span"])
                     and q[4] == b.owner)
        t.reject([(t.d.tokens, glyph.m.handle, t.d.tokens[glyph.m.handle] - {token})], "callee token")
        t.reject([(t.d.hir, "application", t.d.hir["application"] * 2)], "duplicate call")
        t.change(a, "callee", "wrong")
        t.change(a, "successor", [0, 0])
        alternate(t, dst.target, edge.symbols[0])
        alternate(t, dst.target, dst.m.column)
    else:
        j = using(b, a)
        assert t.claim[0] == (j, a, n)
        t.detach(1)
        t.change(j, "copy_type", False)
        t.change(j, "move_out", [1])
        t.change(j, "type", "Other")
        t.reject([(t.d.hir, "use", [])], "missing use")
        t.reject([(t.d.tokens, edge.endpoints[0], set())], "copy link")
        t.wording(dst.m.column, "other")
        t.wording("flag", "other")
        t.wording("a copy of", "a move from", 1)


for n in (3, 4, 24, 25):
    case("known_bugs/1595_struct_arm_parts_moved", 45, n)
for n in (6, 7, 8, 92, 93, 94):
    case("or_pattern_join_review", 6, n)
case("shared_column_let_new_binding", 8, 3)
case("shared_column_let_new_binding", 9, 3)
case("shared_column_scope_end", 10, 3)
for n in (3, 4, 59, 60):
    case("typed_table_columns", 3, n)
summary()
