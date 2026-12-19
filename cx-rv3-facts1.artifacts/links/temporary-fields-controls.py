"""A temporary loan, the exact operand and its separate field receipt."""
from observe_case import Trial, only, replace, summary
from rv3_link_temporary_fields import address, slot, temporary_fields


def check(file, o, n):
    t = Trial(temporary_fields, file, o, n)
    b = t.b
    d = b.d
    assert t.claim[0][0] == n
    i, a = slot(b, n)
    u, stage, via = address(b, a, n)
    q = b.events[u]
    j = only(b.defs[q["place"]["local"]])
    for index, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(index)
        m = d.marks[target]
        for attr, val in [("role", "title"), ("end", 9999), ("endpoints", ("other", None))]:
            t.reject([(d.marks, target, replace(m, **{attr: val}))], attr)
        for style, (start, count) in enumerate(bounds):
            for head, words in b.by_target[target].words[style][start:start+count]:
                new = list(m.words)
                new[style] = new[style].replace(head + words, "Other.")
                t.reject([(d.marks, target, replace(m, words=new))], "sentence " + str(style))
    last = t.claim[1][-1][0]
    m = d.marks[last]
    t.reject([(d.marks, last, replace(m, symbols=("wrong", "")))], "recipient symbol")
    t.reject([(d.hir, "address", [])], "written reference")
    t.reject([(d.hir, "initializer", [])], "initializer")
    t.reject([(d.hir, "application", [])], "written call")
    key = b.by_target[last].m.binding
    tag = only(h for h, label in d.columns.items() if label == m.column.split(".")[0]
               and b.binding(b.by_target[last].m, h) == key)
    t.reject([(d.tokens, tag, d.tokens[tag] - {(key.start, key.stop)})], "recipient definition")
    t.change(j, "callee", "other")
    t.change(j, "successor", [0, 0])
    t.change(j, "type", "Other")
    t.change(u, "kind", "Shared" if q["kind"] != "Shared" else "Mut { kind: Default }")
    t.reject([(b.raw["loans"][q["loan"]], "place", dict(local=0, projection=[]))], "loan place")
    t.change(stage, "place", dict(local=0, projection=[]))
    t.change(n, "move_out", [])
    t.change(n, "copy_type", not b.events[n]["copy_type"])
    t.change(n, "ordinal", 99)
    t.change(n, "type", "Other")
    t.change(i, "aggregate", dict(b.events[i]["aggregate"], arity=88))
    if via:
        t.change(a, "auto_ref", False)
        t.change(via[0], "place", dict(b.events[via[0]]["place"], projection=[]))
    if len(t.claim[0]) > 1:
        outer = t.claim[0][-1]
        t.change(outer, "ordinal", 99)
        t.change(outer, "move_out", [])
        t.change(outer, "type", "Other")
    return t


a = "nested_ext_temp_field_1346"
b = "ext_temp_in_some_or_array_1357"
check(a, 16, 22).wording("field name", "field age", 0)
check(a, 16, 54).wording("mutable", "immutable", 2)
check(a, 16, 78).wording("hh.h.r", "hh.r", 2)
check(b, 4, 17)
check(b, 5, 13).wording("a[0]", "a[1]", 3)
check(b, 6, 4).wording("Some payload of the Some", "Some", 3)
check(b, 6, 12)
check(b, 11, 5)
check("branch_extended_temp_1397", 13, 8).wording("L71", "L70", 2)
check("extended_temp_block_branch_1383", 4, 8)
check("nested_extended_temporary", 8, 26)
check("combos/temp_ext_inside_struct_literal_ref_field", 6, 8)
summary()
