"""A move or copy from a returned tuple, record or fixed array."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_result_fields import result_fields, returned, slot


def check(name, o, i):
    x = Trial(result_fields, name, o, i)
    (index, j, *_), refs, _ = x.claim
    assert index == i
    b = x.b
    c = returned(b, j)
    r = b.events[j]
    l = r["place"]["local"]
    pos, prefix = slot(b, c, j)
    field = prefix.strip()
    for n, (k, *_) in enumerate(refs):
        m = x.d.marks[k]
        x.detach(n)
        x.wording(c.target(), "other_call", n)
        for attr, val in (("end", 987), ("role", "fn")):
            x.reject([(x.d.marks, k, replace(m, **{attr: val}))], attr)
        if n != 2:
            x.wording(field, "other field", n)
    if len(refs) == 3:
        x.wording("can’t use", "can still use", 2)
        h = x.d.marks[refs[1][0]].endpoints[0]
        key = b.d.temp_bindings[h]
        assert key.local == l
        x.reject([(b.v[l]["source"], "span", [0, 3])], "temporary origin")
    else:
        glyph = only(t.m for t in b.lines[c.written[8]]
                     if t.m.role == "fn" and t.m.endpoints == x.d.marks[refs[1][0]].endpoints
                     and c.written[6:8] in x.d.tokens[t.m.handle])
        x.reject([(x.d.tokens, glyph.handle, x.d.tokens[glyph.handle] - {c.written[6:8]})], "glyph token")
    x.reject([(x.d.hir, "application", [])], "HIR application")
    x.reject([(x.d.hir, "binding", [])], "HIR binding")
    x.change(i, "op", "Ref")
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(i, "type", "u8")
    x.change(j, "place", dict(local=l, projection=[]))
    x.change(j, "type", "u8")
    x.change(j, "ordinal", 1)
    x.change(j, "fields", ["different"])
    x.change(j, "copy_type", not r["copy_type"])
    x.change(c.result, "callee", "wrong")
    x.change(c.result, "successor", [0, 0])
    x.change(c.result, "type", "u32")
    x.change(c.result, "place", dict(local=0, projection=[]))
    if r["k"] == "Copy":
        x.change(j, "move_out", [1])
        k = refs[1][0]
        m = x.d.marks[k]
        for style in (0, 1):
            words = list(m.words)
            words[style] = words[style].replace("a copy of", "ownership of").replace("Copy from", "Move from")
            x.reject([(x.d.marks, k, replace(m, words=words))], "copy versus move")
    else:
        x.change(j, "move_out", [])
    step = r["place"]["projection"][0]
    if "field" in step:
        x.change(j, "place", dict(local=l, projection=[dict(field=1-pos)]))
        x.reject([(b.v[l], "product_fields", 0)], "no field positions")
    else:
        for attr, val in (("offset", 99), ("min_length", 0), ("from_end", True)):
            index = dict(step["constant_index"], **{attr: val})
            x.change(j, "place", dict(local=l, projection=[dict(constant_index=index)]))
    return x


pair = "combos/generic_mem_swap_vs_destr_assign_swap"
a, d = check(pair, 8, 7), check(pair, 8, 9)
for x, j in ((a, 8), (d, 10)):
    field = x.b.events[j]["place"]["projection"][0]["field"]
    other = 1 - field
    read = only(r for r in x.raw["events"] if r == x.b.events[j])
    x.reject([(read, "place", dict(local=3, projection=[dict(field=other)])),
              (read, "fields", [str(other)])], "other complete field")
    x.wording("first" if not field else "second", "second" if not field else "first", 1)
    x.reject([(x.d.hir, "initializer", [])], "no tuple initializer")
d.change(8, "place", dict(local=3, projection=[dict(field=1)]))
check("combos/match_scrutinee_temp_drops_on_arm_panic", 9, 2)
check("combos/split_mut_method_returns_disjoint_refs_from_one_self", 8, 15)
check("rv3_temporary_places", 10, 5)
check("code_panel_colours_1189_1190", 9, 79)
check("p4_result_loans", 7, 32)
check("shapes/v13_s20_split_at_mut", 3, 21)
check("shapes/v13b_d3_mid_shared_split", 3, 81)
for x in (check("aggregate_reborrow_1657", 11, 16), check("temporary_field_moved_out", 13, 1),
          check("temporary_field_moved_out", 13, 15)):
    x.reject([(x.d.hir, "field", [])], "no HIR field")
array = "temporary_let_else_update_matched_field"
check(array, 28, 159)
nested = check(array, 28, 44)
for n in range(3):
    nested.wording("matching Ok", "matching Err", n)
summary()
