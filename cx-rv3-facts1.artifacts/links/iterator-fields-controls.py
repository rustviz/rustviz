"""The binding receipt by itself must not credit the Copy or Move."""
from observe_case import Trial, only, replace, summary
from rv3_link_iterator_fields import iterator_fields, source, using


def trial(f, o, i, label, cue):
    t = Trial(iterator_fields, f, o, i)
    b = t.b
    n = using(b, i)
    j, tag, desc = source(b, i, n)
    assert t.claim[0] == (i,) and not b.reasons[n] and label in desc
    pos = t.claim[1][0][0]
    m = t.d.marks[pos]
    t.detach(0)
    t.reject([(t.d.marks, pos, replace(m, role="call"))], "role")
    t.reject([(t.d.marks, pos, replace(m, symbols=("other", "")))], "symbols")
    t.reject([(t.d.tokens, m.handle, set())], "missing token")
    t.wording(label, "other", 0)
    t.wording(cue, "Elsewhere", 0)
    ty = "Option" if "Option" in m.words[0] else "immutable reference" if "reference" in m.words[0] else "String"
    t.wording(ty, "Other", 0)
    for kind in ("cycle", "definition", "binding"):
        t.reject([(t.d.hir, kind, [])], "missing " + kind)
        t.reject([(t.d.hir, kind, t.d.hir[kind]*2)], "ambiguous " + kind)
    t.reject([(t.d.hir, "use", [])], "lost code reference")
    v = b.v[b.events[i]["place"]["local"]]
    t.reject([(v["pattern"], "callsite", [0, 1])], "different loop")
    t.reject([(v["pattern"], "lowering", [])], "different lowering")
    t.change(j, "successor", [0, 0])
    t.change(j, "callee", "other::next")
    t.change(j, "type", "Option<Other>")
    t.change(tag, "variants", [])
    t.change(tag, "input", dict(local=0, projection=[]))
    t.change(n, "fields", ["0", "other"])
    r = b.events[n]
    p = r["place"]
    path = p["projection"]
    for k, step in enumerate(path):
        other = list(path)
        if step == "deref":
            other.pop(k)
        elif k == 0:
            other[k] = dict(downcast=0)
        else:
            other[k] = dict(field=(step["field"] + 1) % 3)
        t.change(n, "place", dict(p, projection=other))
    t.change(n, "op", "Cast")
    t.change(n, "ordinal", 1)
    t.change(n, "copy_type", not r["copy_type"])
    t.change(n, "move_out", [] if r["move_out"] else [199])
    t.change(n, "type", "Other")
    t.change(i, "type", "Other")
    t.change(i, "op", "Ref")
    t.change(i, "place", dict(b.events[i]["place"], projection=[dict(field=0)]))
    if label == "field name":
        q = next(q for q in b.kind["Assignment"] if b.events[q].get("aggregate")
                 and b.events[q]["aggregate"].get("adt") == "P")
        a = b.events[q]["aggregate"]
        t.change(q, "aggregate", dict(a, fields=a["fields"][::-1]))


each = "On each pass"
opt = "combos/continue_inside_if_let_chain_drops_moved_binding"
trial(opt, 3, 21, "first", each)
trial(opt, 3, 23, "second", each)
trial("for_destructure_1390", 6, 37, "first", each)
trial("for_destructure_1390", 6, 244, "field name", "L18")
trial("for_destructure_1390", 6, 357, "first field of the first", "L22")
trial("for_destructure_1390", 6, 361, "second", "L22")
trial("for_pattern_rest_drop_1434", 7, 257, "field name", "L24")
trial("for_pattern_rest_drop_1434", 7, 42, "first", each)
trial("one_line_diamond_1306_1308_1309", 21, 26, "third", each)
trial("one_line_nested_fork_1278", 12, 24, "second", each)
trial("for_ref_copy_str", 3, 82, "behind", each)
trial("for_ref_copy_str", 3, 208, "first", "after another ends")
trial("for_ref_copy_str", 3, 314, "behind", "L17")
summary()
