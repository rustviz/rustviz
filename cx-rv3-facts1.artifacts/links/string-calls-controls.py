"""Match two-phase calls to both captions, a precise cause and a real return."""
from observe_case import Trial, only, replace, summary
from rv3_link_string_calls import phases, string_calls
from rv3_paths import outcomes


def check(f, o, pin, method, route):
    t = Trial(string_calls, f, o, pin)
    b, d = t.b, t.d
    (i, write, act, move), (dot, glyph), _ = t.claim
    assert pin == i
    ph = phases(b, i)
    c = ph.invoke
    assert ph.cuts() == (i, write, act, move) and ph.end is not None and c.function == method
    e = b.events[i]
    loan = b.raw["loans"][e["loan"]]
    p = e["place"]
    source = d.marks[dot[0]]
    assert source.role == "dot" and d.marks[glyph[0]].role == "call"
    for h, (pos, *bounds) in enumerate((dot, glyph)):
        m = d.marks[pos]
        t.detach(h)
        for prop, value in [("end", 9999), ("role", "title"), ("symbols", ("other", "")),
                            ("handle", "missing"), ("endpoints", ("other", None))]:
            t.reject([(d.marks, pos, replace(m, **{prop: value}))], prop)
        t.wording(method, "keep", h)
        for style, (start, width) in enumerate(bounds):
            for cue, word in b.by_target[pos].words[style][start:start + width]:
                for orig, alt in [(word, "Other operation."), (cue, "On this path, ")]:
                    if orig:
                        words = list(m.words)
                        words[style] = words[style].replace(orig, alt)
                        t.reject([(d.marks, pos, replace(m, words=words))], "sentence " + str(style))
    for prop in ["editable", "use", "application", "argument", "definition"]:
        t.reject([(d.hir, prop, [])], prop)
    if e["fields"]:
        t.change(i, "fields", ["other"])
        t.reject([(d.hir, "field", [])], "field")
    t.change(write, "op", "Use")
    t.change(write, "auto_ref", False)
    t.change(write, "type", "T")
    t.change(write, "unsize_slice", True)
    t.change(i, "kind", "Shared")
    t.change(i, "region", 99999)
    t.change(i, "store", dict(local=0, projection=[]))
    t.change(i, "place", dict(local=0, projection=[]))
    if len(b.raw["loans"]) > 1:
        t.change(act, "loan", (e["loan"] + 1) % len(b.raw["loans"]))
    t.change(act, "place", dict(local=0, projection=[]))
    t.change(move, "copy_type", True)
    t.change(move, "move_out", [])
    t.change(move, "ordinal", 2)
    t.change(move, "type", "T")
    t.change(move, "place", dict(local=0, projection=[]))
    t.change(c.result, "callee", "Other::" + method)
    t.change(c.result, "successor", [0, 0])
    t.change(c.result, "arity", 3)
    t.change(c.result, "unit", False)
    t.change(ph.end, "imaginary", True)
    t.change(ph.end, "place", dict(local=0, projection=[]))
    if len(b.raw["loans"]) > 1:
        t.change(ph.end, "loan", (e["loan"] + 1) % len(b.raw["loans"]))
    t.reject([(loan, "activate", e["at"])], "activation point")
    t.reject([(loan, "place", dict(local=0, projection=[]))], "wrong loan")
    t.reject([(b.raw["indexed"], str(e["region"]), "")], "region")
    edge = [b.events[ph.end]["successor"], e["loan"]]
    exits = [v for v in b.raw["region_exits"] if v != edge]
    t.reject([(b.raw, "region_exits", exits)], "exit")
    t.reject([(c.block, "method", False)], "method")
    t.reject([(c.block, "callee", "Other::" + method)], "call")
    t.reject([(c.block["arguments"][0], "span", [0, 1])], "receiver")
    key = source.binding
    handle = only(h for h, col in d.columns.items() if col == key.name and b.binding(source, h) == key
                  and (key.start, key.stop) in d.tokens.get(h, ()))
    t.reject([(d.tokens, handle, d.tokens[handle] - {(key.start, key.stop)})], "root token")
    if route == "box":
        taken = only(b.defs[key.local])
        t.change(taken, "callee", "Other::new")
        t.change(taken, "type", "T")
        if e["fields"]:
            store = only(j for j in b.placements[only(b.reasons[i])]["via"] if b.events[j].get("aggregate"))
            shape = b.events[store]["aggregate"]
            t.change(store, "aggregate", dict(shape, fields=list(reversed(shape["fields"]))))
    else:
        t.reject([(d.hir, "leg", [])], "leg")
        t.reject([(d.tokens, source.handle, d.tokens[source.handle] - {tuple(b.site(i)["span"])})], "receiver token")
    if route == "match":
        t.reject([(d.hir, "match", [])], "match")
        arm = only(v for v in d.hir["leg"] if v[4] == b.owner and v[-1] == "match")
        t.reject([(d.hir, "leg", [*d.hir["leg"], (*arm[:6], 1, *arm[7:])])], "second arm")
    if route == "if":
        for _, _, switch, _, _ in outcomes(b, e["at"][0]):
            block = b.blocks[switch]
            t.reject([(block, "switch", [])], "switch")
            temp = only(b.defs[block["tested"]["local"]])
            t.change(temp, "type", "T")


for args in [
    ("box_deref_call_lender_1505", 13, 178, "push", "box"),
    ("element_box_field_borrow_1176", 7, 155, "push", "box"),
    ("match_ref_binding_last_use", 3, 57, "push_str", "match"),
    ("match_shared_ref_binding_last_use", 3, 64, "push_str", "match"),
    ("or_pattern_ref_last_use", 3, 63, "push_str", "match"),
    ("fork_write_ends_1884", 6, 32, "push", "if"),
    ("rv3_part_loan_arms", 8, 19, "clear", "if"),
    ("p4_join_review", 9, 15, "push", "if"),
    ("p4_join_review", 18, 18, "push", "if"),
    ("rv3_1916_drop_holder_short_circuit_release", 9, 39, "clear", "if"),
]:
    check(*args)
summary()
