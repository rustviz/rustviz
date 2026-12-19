"""Check exact element offsets and the source interval after disjoint moves."""
from observe_case import Trial, only, replace, summary
from rv3_link_array_patterns import array_patterns, history, pattern, shape


def check(f, o, n):
    x = Trial(array_patterns, f, o, n)
    b = x.b
    d = b.d
    e = b.events[n]
    i = only(b.peers(e["at"], "Assignment"))
    l, path, member, length, offsets = shape(b, n)
    init, k = pattern(b, i, n, length, offsets, member)
    assert x.claim[0] == ((n, i) if path else (n,)) and len(x.claim[1]) == 3
    for ix, (target, *bounds) in enumerate(x.claim[1]):
        x.detach(ix)
        m = d.marks[target]
        for attr, val in [("role", "title"), ("endpoints", ("other", None)),
                          ("symbols", ("other", "")), ("end", 9999)]:
            x.reject([(d.marks, target, replace(m, **{attr: val}))], attr)
        for s, (start, size) in enumerate(bounds):
            for j in range(start, start + size):
                cue, text = b.by_target[target].words[s][j]
                words = list(m.words)
                words[s] = words[s].replace(cue + text, "Other event.")
                x.reject([(d.marks, target, replace(m, words=words))], "sentence " + str(s))
    m = b.by_target[x.claim[1][0][0]].m
    key = b.binding(m, m.endpoints[0])
    use = only(z for z in d.hir["use"] if z[4] == b.owner and init[0] <= z[0] < z[1] <= init[1])
    root = only(h for h, a in d.columns.items() if a == key.name and b.binding(m, h) == key)
    for h, token in [(root, (key.start, key.stop)), (root, use[:2]),
                     (m.endpoints[1], tuple(b.site(i)["span"]))]:
        x.reject([(d.tokens, h, d.tokens[h] - {token})], "code token")
    for h in ("binding", "initializer", "use"):
        x.reject([(d.hir, h, [])], h)
        x.reject([(d.hir, h, d.hir[h] * 2)], "duplicate " + h)
    x.reject([(d.hir["use"], d.hir["use"].index(use), (*use[:5], 9, 12, *use[7:]))], "wrong definition")
    if member:
        x.reject([(d.hir, "field", [])], "field")
        x.reject([(d.tokens, m.endpoints[0], set())], "member token")
        x.reject([(b.v[l], "product_fields", 0)], "arity")
        x.change(n, "fields", ["other"])
        x.change(n, "place", dict(local=l, projection=[dict(field=99), e["place"]["projection"][-1]]))
    else:
        x.reject([(b.v[l], "ty", "[u8; 1]")], "array type")
    x.change(n, "move_out", [])
    x.change(n, "copy_type", True)
    x.change(n, "ordinal", 1)
    x.change(n, "type", "Other")
    x.change(n, "op", "Call")
    x.change(i, "type", "Other")
    x.change(i, "op", "Ref")
    x.change(i, "successor", [0, 0])
    x.reject([(b.v[k], "copy_type", True)], "copy binding")
    for key, val in [("offset", (offsets[0]+1) % length), ("min_length", length + 1), ("from_end", True)]:
        index = dict(e["place"]["projection"][-1]["constant_index"], **{key: val})
        x.change(n, "place", dict(local=l, projection=path + [dict(constant_index=index)]))
    for j in history(b, n, l, path, length)[1]:
        if j != n:
            x.change(j, "move_out", [])
            x.change(j, "place", e["place"])
    return x


a = "slice_patterns_all_elems_1302"
check(a, 3, 8)
check(a, 3, 10).wording("arr[0]", "arr[1]", 1)
check(a, 4, 15).wording("tri[1]", "tri[2]", 1)
check(a, 6, 15)
check("combos/enum_array_slice_pat_partial_consume", 9, 4)
check("combos/array_rest_pat_drop_order_with_custom_drop", 9, 11)
check("known_bugs/1595_struct_arm_parts_moved", 43, 6)
check("known_bugs/1711_struct_inner_moves", 8, 2)
check("fx1_intu10_followups", 21, 4)
check("combos/slice_pat_through_box_array_partial_move", 3, 2)
summary()
