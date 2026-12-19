"""Challenge the receiver, adjustment, method and repeated String slots."""
from observe_case import Trial, only, replace, summary
from rv3_arguments import sole
from rv3_calls import call
from rv3_inventory import loc
from rv3_link_deref import consumer
from rv3_link_o_dereferencing import direct, receiver, run
from rv3_words import clauses


def check(program, body, i, n, form, cue=None):
    pair = form == "separate arguments"
    reason = ("Deref input loans for " if pair else "Deref input loan for ") + form
    x = Trial(run, program, body, i, expect=reason)
    b = x.b
    q = receiver(b, n)
    assert q.first == i and len(x.claim[0]) == (2 if pair else 1)
    c = call(b, n)
    a, m, j = q.store, q.moved, q.first
    e = b.events[j]
    l = e["place"]["local"]
    r = b.events[n]["place"]["local"]
    h = x.d.hir
    hit = only(x.claim[1])
    p = hit[0]
    t = b.by_target[p]
    mark = t.m
    x.detach(0)
    x.wording("borrow", "copy", 0)
    if cue:
        x.wording(cue, "When X", 0)
        x.wording(cue, "On this path", 0)
    if form == "star":
        x.wording("for *", "for &", 0)
    elif form == "method":
        target, _, via = consumer(b, q)
        x.wording(target.function, "other", 0)
        x.reject([(target.block, "method", False)], "lost method")
        x.reject([(target.block, "call_source", "OverloadedOperator")], "adjustment only")
        x.change(target.result, "callee", "other")
        x.change(via[0], "place", b.events[n]["place"])
        x.change(via[1], "op", "Use")
        x.change(via[2], "place", dict(local=0, projection=[]))
        x.change(via[3], "ordinal", 2)
    elif pair:
        target, _, via = consumer(b, q)
        callee = only(raw for raw in b.d.bodies.values() if raw["name"] == target.block["callee"])
        x.wording("c in " + target.function, "d in " + target.function, 0)
        x.wording("d in " + target.function, "x in " + target.function, 0)
        for pos in (1, 2):
            x.reject([(callee["vars"][pos], "ty", "&String")], "formal type")
            x.reject([(callee["vars"][pos], "names", [])], "formal identity")
            x.reject([(target.block["arguments"][pos - 1], "span", [0, 1])], "argument source")
        x.change(via[-1], "ordinal", 0)
        x.change(via[0], "place", b.events[n]["place"])
        for other in x.claim[0]:
            x.change(other, "place", b.events[n]["place"])
    else:
        x.wording("dereferenc", "read", 0)
    for key, val in (("end", mark.line + 1), ("endpoints", mark.endpoints[::-1]), ("role", "arrow")):
        x.reject([(x.d.marks, p, replace(mark, **{key: val}))], key)
    for style, (start, length) in enumerate(hit[1:]):
        words = list(clauses(mark.words[style]))
        got = words[start:start + length]
        for alt in ([], got + got, ["When X, " + got[0], *got[1:]]):
            replacement = list(mark.words)
            replacement[style] = " ".join(words[:start] + alt + words[start + length:])
            x.reject([(x.d.marks, p, replace(mark, words=replacement))], "occurrence " + str(style))
        if pair:
            assert length == 4
            for alt in (got[2:] + got[:2], [*got[:2], got[3], got[2]]):
                replacement = list(mark.words)
                replacement[style] = " ".join(alt)
                x.reject([(x.d.marks, p, replace(mark, words=replacement))], "reordered arguments")
    src = mark
    if not direct(b, hit):
        glyph = only(u for u in b.lines[mark.line] if u.m.role == "call" and u.m.handle == mark.handle)
        src = glyph.m
        for key, val in (("hit", None), ("column", "other"), ("lane", "99.1"), ("role", "line"),
                         ("line", mark.line + 1), ("binding", None), ("symbols", ("x", "y"))):
            x.reject([(x.d.marks, glyph.target, replace(src, **{key: val}))], "glyph " + key)
    node = only(el for el in x.d.panel.iter() if el.get("data-rv-id") == src.id)
    for key in ("data-hash", "data-rv-line", "data-tooltip-text", "data-tooltip-brief"):
        x.reject([(node.attrib, key, "9999")], "physical " + key)
    for what in ("use", "binding", "definition"):
        x.reject([(h, what, [])], "missing " + what)
        x.reject([(h, what, h[what] * 2)], "ambiguous " + what)
    if form in ("receiver", "method", "separate arguments"):
        x.reject([(h, "argument", [])], "missing receiver or slot")
        x.reject([(h, "application", [])], "missing application")
    if form == "field" or e["fields"]:
        x.reject([(h, "field", [])], "missing field")
    if form == "field":
        child = sole(b, n)
        x.change(child, "place", dict(local=r, projection=["deref", {"field": 1}]))
        x.change(child, "fields", ["1"])
    x.reject([(b.v[l], "guard_ref", True)], "guard reference")
    x.reject([(c.block, "method", False)], "free function")
    x.reject([(c.block, "call_source", "Normal")], "explicit call")
    x.reject([(c.block, "real", False)], "imaginary call")
    arg = c.block["arguments"][0]
    x.reject([(arg, "macros", [[999, "other"]])], "expanded operand")
    x.reject([(arg, "span", [0, 1])], "wrong operand")
    for j in (i, n):
        x.reject([(b.site(j), "macros", [[999, "other"]])], "macro instruction")
        x.reject([(b.site(j), "callsite", [0, 1])], "wrong source")
    x.change(i, "place", b.events[n]["place"])
    x.change(i, "store", b.events[n]["place"])
    x.change(i, "kind", "Shared" if q.mutable else "Mut { kind: Default }")
    x.change(a, "op", "Use")
    x.change(a, "auto_ref", not b.events[a]["auto_ref"])
    x.change(a, "type", "&Other")
    x.change(m, "place", b.events[n]["place"])
    x.change(m, "copy_type", q.mutable)
    x.change(m, "move_out", [])
    x.change(m, "ordinal", 0)
    x.change(m, "type", "&Other")
    x.change(n, "callee", "other")
    x.change(n, "arity", 2)
    x.change(n, "successor", [0, 0])
    x.change(n, "type", "&Other")
    x.reject([(b.v[r], "immutable_ref", q.mutable)], "wrong result mutability")
    x.reject([(b.v[r], "ty", "&Other")], "wrong result type")
    if e["loan"] is not None:
        loan = x.raw["loans"][e["loan"]]
        x.reject([(loan, "store", b.events[n]["place"])], "loan store")
        x.reject([(loan, "place", b.events[n]["place"])], "loan origin")
        x.reject([(loan, "at", b.events[m]["at"])], "loan issued later")
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    for z in (i, n):
        x.reject([(regions, str(e["region"]), loc(b.events[z]["at"]) + "}")], "truncated region")


check("manually_drop_local", 8, 80, 82, "star")
check("manually_drop_maybe_moved_1147", 16, 9, 11, "star", "When c is true")
check("manually_drop_maybe_moved_1147", 17, 30, 32, "star", "On each pass")
check("p4_note_review", 12, 17, 19, "star")
check("rc_inside_flag", 4, 33, 35, "star")
check("p4_result_loans", 6, 1, 5, "adjustment")
check("borrow_through_aggregate_1340", 47, 55, 70, "adjustment")
check("shapes/cxrt1_f4_guard_reference", 6, 2, 6, "field")
check("shapes/cxrt1_p28_ref_map", 6, 46, 48, "field")
check("shapes/cxrt1_p28_ref_map", 6, 61, 63, "field")
check("combos/break_value_drops_refcell_guard_before_outer_borrow_mut", 4, 13, 15, "receiver")
loop = "combos/continue_releases_refmut_guard_before_next_iter_borrow"
check(loop, 4, 74, 76, "receiver", "On each pass where the comparison is false")
check(loop, 4, 53, 55, "method", "On each pass where the comparison is true")
check("get_mut_write_861", 6, 296, 298, "method")
check("shapes/v13b_f19_retain_sort_closure", 3, 32, 34, "method")
check("struct_from_call_unread_field_1355", 15, 1, 10, "separate arguments")
check("struct_from_call_unread_field_1355", 16, 21, 29, "separate arguments")
summary()
