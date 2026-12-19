"""Distinguish the guard loan, scratch slot, and successful binding."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_guard_slots import guard_slots, view_pair


def check(f, o, n):
    x = Trial(guard_slots, f, o, n)
    b = x.b
    i, a, g, name, put, read = view_pair(b, n)
    (k, *rest), = x.claim[1]
    m = x.d.marks[k]
    assert x.claim[0] == (n,)
    x.detach(0)
    for attr, val in (("end", 9999), ("role", "fn"), ("endpoints", (None, None))):
        x.reject([(x.d.marks, k, replace(m, **{attr: val}))], attr)
    if m.lane:
        x.reject([(x.d.marks, k, replace(m, lane=""))], "missing lane")
    for style, (start, width) in enumerate(rest):
        text = b.by_target[k].words[style][start][1]
        words = list(m.words)
        words[style] = words[style].replace(text, "The guard copies a different binding.")
        x.reject([(x.d.marks, k, replace(m, words=words))], "guard words " + str(style))
    for table in ("definition", "guard", "binding"):
        x.reject([(x.d.hir, table, [])], "missing " + table)
    x.reject([(x.d.legs, (b.owner, f"{g[5]}.{g[6]}"), ())], "missing arm")
    q = b.events[i]
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "missing inferred points")
    x.reject([(b.raw["loans"][q["loan"]], "store", dict(local=0, projection=[]))], "wrong loan")
    v = b.v[q["store"]["local"]]
    x.reject([(v, "immutable_ref", False)], "mutable slot")
    x.reject([(v, "ty", "&Wrong")], "slot type")
    x.change(i, "kind", "Mut { kind: Default }")
    x.change(a, "type", "&Wrong")
    x.change(put, "place", dict(local=0, projection=[]))
    x.change(read, "ordinal", 1)
    x.change(read, "place", dict(local=0, projection=[]))
    x.change(read, "copy_type", not b.events[read]["copy_type"])
    return x


pair = "combos/guard_with_at_binding_copy_range"
array = "combos/guard_with_slice_pattern_array_move"
tmp = "scrutinee_temp_split_1386"
check(pair, 3, 37).wording("req.0", "req.1", 0)
check(pair, 3, 40).wording("for url", "for code", 0)
check(array, 3, 8).wording("arr[0]", "arr[1]", 0)
check(array, 3, 11).wording("for b", "for a", 0)
check("slice_elem_moves_1285", 6, 28)
check("geometry_1907/rv3_1907_2711_28_arrow_along_leg", 3, 40).wording("both tests", "neither test", 0)
check("shapes/v13_s10_guard_borrow_binding", 3, 67).wording("On each pass", "After the loop", 0)
check("match_tuple_literal_moves", 3, 111).wording("t.1.0", "t.1.1", 0)
check("ctor_scrutinee_807", 11, 11).wording("Some arm", "None arm", 0)
check("scrutinee_temp_taken_1367", 13, 24).wording("Ok arm", "Err arm", 0)
check("match_on_borrow_binding_1235", 6, 7)
check(tmp, 19, 13)
check(tmp, 19, 16)
check("combos/match_scrutinee_temp_drops_on_early_return", 9, 4)
summary()
