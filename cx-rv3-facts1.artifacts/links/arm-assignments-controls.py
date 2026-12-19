"""Two different reads of the value supplied by a conditional assignment."""
from observe_case import Trial, only, replace, summary
from rv3_link_arm_assignments import arm_assignments, route


def check(f, o, i, pin):
    x = Trial(arm_assignments, f, o, pin)
    b = x.b
    d = b.d
    path, h, old = route(b, i)
    n, a, j, put = path
    assert x.claim[0] == path and put == i and len(x.claim[1]) == (3 if old else 2)
    for ix, (pos, *bounds) in enumerate(x.claim[1]):
        x.detach(ix)
        m = d.marks[pos]
        for attr, val in [("end", 9999), ("role", "title"), ("endpoints", ("other", None)),
                          ("symbols", ("other", ""))]:
            x.reject([(d.marks, pos, replace(m, **{attr: val}))], attr)
        for s, (start, size) in enumerate(bounds):
            seq = b.by_target[pos].words[s]
            assert start == 0 and len(seq) == size
            cue = seq[0][0]
            assert cue
            words = list(m.words)
            words[s] = words[s].replace(cue, "In the None arm, ")
            x.reject([(d.marks, pos, replace(m, words=words))], "condition " + str(s))
            for _, sentence in seq:
                words = list(m.words)
                words[s] = words[s].replace(sentence, "Another event.")
                x.reject([(d.marks, pos, replace(m, words=words))], "words " + str(s))
            words = list(m.words)
            words[s] = words[s].replace(cue, cue + "Another read. ")
            x.reject([(d.marks, pos, replace(m, words=words))], "extra " + str(s))
    marker = d.marks[x.claim[1][0][0]]
    for handle, span in zip(marker.endpoints, (h[10:12], h[6:8]), strict=True):
        binding = b.binding(marker, handle)
        for token in (span, (binding.start, binding.stop)):
            x.reject([(d.tokens, handle, d.tokens[handle] - {token})], "code token")
        x.reject([(d.by_definition, (o, binding.start, binding.stop), None)], "definition")
        use = only(u for u in d.hir["use"] if u[4] == o and u[:2] == span)
        for key, value in [("missing use", [u for u in d.hir["use"] if u != use]),
                           ("ambiguous use", d.hir["use"] + [use])]:
            x.reject([(d.hir, "use", value)], key)
    x.reject([(d.hir, "operation", d.hir["operation"] + [h])], "duplicate assignment")
    x.reject([(d.hir, "operation", [q for q in d.hir["operation"] if q != h])], "assignment")
    if len(old) != 1:
        for key in ("leg", "block", "test"):
            x.reject([(d.hir, key, [])], key)
    if old:
        x.change(old[0], "normal", [0, 0])
        x.change(old[0], "replace", False)
        x.change(old[0], "glue", False)
        if len(old) == 2:
            run = only(r for r in x.raw["runtime"] if r["at"] == b.events[old[0]]["at"])
            x.reject([(run, "cleanup", True)], "cleanup")
        else:
            x.change(old[0], "absent", [])
    x.change(n, "copy_type", not b.events[n]["copy_type"])
    x.change(n, "move_out", [] if old else [1])
    x.change(j, "move_out", [])
    x.change(j, "copy_type", not b.events[j]["copy_type"])
    for q in path:
        x.change(q, "type", "Other")
        x.change(q, "op", "Call")
        x.change(q, "place", dict(b.events[q]["place"], projection=[dict(field=0)]))
        if q in (n, j):
            x.change(q, "ordinal", 1)
        else:
            x.change(q, "successor", [0, 0])
            x.change(q, "unsize_slice", True)


a = "edition2024/chain_block_if_1287"
check(a, 7, 14, 13)
check(a, 9, 14, 15)
check("edition2024/if_let_chain_nested_effects", 4, 14, 12)
check("edition2024/if_let_chain_assign_no_else", 3, 10, 10)
g = "combos/cond_init_generic_param_used_twice_only_if_copy"
check(g, 5, 9, 7)
check(g, 5, 19, 20)
summary()
