"""Field identity, exact call occurrence and numbered source consequences."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_calls import call
from rv3_link_literal_inputs import literal_inputs, product


def trial(name, owner, index, which):
    x = Trial(literal_inputs, name, owner, index)
    b = x.b
    e = b.events[which]
    put = only(b.peers(e["at"], "Assignment"))
    q = product(b, put)
    pos = e["ordinal"]
    x.change(which, "ordinal", 999)
    x.change(which, "move_out", [])
    x.change(which, "type", "()")
    x.change(which, "copy_type", not e["copy_type"])
    x.change(put, "type", "()")
    x.change(put, "place", dict(local=0, projection=[]))
    x.change(put, "aggregate", dict(q.shape, constants=[pos]))
    x.reject([(b.v[q.local], "product_fields", 0)], "arity")
    x.reject([(x.d.hir, "product_expr", [])], "missing literal")
    x.reject([(x.d.hir, "member_expr", [])], "missing slot")
    x.reject([(b.site(put), "span", [0, 1])], "other product")
    for j, (target, *spans) in enumerate(x.claim[1]):
        x.detach(j)
        m = x.d.marks[target]
        for key, val in [("end", m.end + 1), ("role", "line")]:
            x.reject([(x.d.marks, target, replace(m, **{key: val}))], key)
        if m.role == "arrow":
            x.reject([(x.d.marks, target, replace(m, symbols=(m.symbols[0], "elsewhere")))], "destination")
        for style, (start, size) in enumerate(spans):
            for k in range(start, start+size):
                label, text = b.by_target[target].words[style][k]
                words = list(m.words)
                words[style] = words[style].replace(label + text, "Unrelated field.")
                x.reject([(x.d.marks, target, replace(m, words=words))], f"clause {style}")
    return x


def fresh(name, owner, index, which):
    x = trial(name, owner, index, which)
    b = x.b
    i = b.definition(which)
    c = call(b, i)
    x.change(i, "type", "()")
    x.change(i, "callee", "other")
    x.reject([(b.site(i), "callsite", [0, 1])], "callsite")
    x.reject([(x.d.hir, "application", [h for h in x.d.hir["application"] if h != c.written])], "application")
    x.reject([(c.block, "callee", "different")], "wrong function")
    x.reject([(c.block, "targets", [])], "no normal edge")
    tokens = [(b.d.tokens, h, points - {c.written[6:8]}) for h, points in b.d.tokens.items()
              if c.written[6:8] in points]
    x.reject(tokens, "other function token")
    return x


repeat = "let_literal_fresh_elements"
a = fresh(repeat, 4, 0, 3)
a.wording("first field", "second field", 0)
# Keep both calls, both names, the endpoint and the field count.
args = a.d.hir["member_expr"]
first = next(h for h in args if h[4] == 4 and h[2] == 10 and h[6] == 0)
a.reject([(a.d.hir, "member_expr",
           [(*h[:6], 1-h[6]) if h[4:6] == first[4:6] else h for h in args])], "swapped HIR slots")
fresh(repeat, 4, 4, 4)
fresh(repeat, 4, 15, 15)
for j, n in ((394, 452), (453, 453), (454, 454)):
    fresh("borrow_through_aggregate_1340", 52, j, n)
fresh("destructure_assign_literal_temp_1387", 9, 1, 4)
fresh("scrutinee_literal_move_1362", 7, 135, 135)
fresh("temporary_cow_drop_1780", 6, 10, 14)
fresh("temporary_drop_macros_literals", 7, 13, 13)
fresh("combos/refcell_borrow_copy_extracts_value_releasing_guard", 8, 26, 26)
s = trial("constructor_provenance_st2", 9, 227, 233)
s.wording("field number 4", "field number 3", 1)
s.change(228, "move_out", [])
s.change(227, "op", "Cast")
s.reject([(s.d.hir, "use", [])], "source token")
summary()
