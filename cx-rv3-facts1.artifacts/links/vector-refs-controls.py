"""Pin the builder, source address, array move and any receiving let."""
from observe_case import Trial, only, replace, summary
from rv3_link_vector_refs import route, vector_refs


def trial(f, owner, key, *, slot=None, word=None, closing=False):
    t = Trial(vector_refs, f, owner, key)
    b = t.b
    n = slot or key
    a = b.definition(n)
    i = only(b.peers(b.events[n]["at"], "Assignment"))
    src, first, j = route(b, n, a, tuple(b.site(a)["span"]))
    k = only(q for q in b.kind["CallResult"] if b.site(q)["callsite"] == b.site(i)["callsite"]
             and b.events[q]["callee"] == "std::boxed::box_assume_init_into_vec_unsafe")
    assert k is not None and {first, n} <= set(t.claim[0])
    for mark in range(0, len(t.claim[1]), 2):
        t.detach(mark)
        ix = t.claim[1][mark][0]
        m = t.d.marks[ix]
        t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
        t.reject([(t.d.tokens, m.handle, set())], "lost definition")
        for style, (old, new) in enumerate((("starts here", "ends here"), ("borrowed", "returned"))):
            if mark:
                break
            words = list(m.words)
            words[style] = words[style].replace(old, new)
            assert words[style] != m.words[style]
            t.reject([(t.d.marks, ix, replace(m, words=words))], "start style " + str(style))
    t.wording("element 0", "element 7", 0)
    if word:
        t.wording(word, "wrong", 0)
    if closing:
        t.wording("let ends on L", "let starts on L", 2)
        t.reject([(t.d.hir, "initializer", [])], "missing let")
    if src != j:
        t.change(j, "place", dict(b.events[j]["place"], projection=[]))
        t.change(a, "auto_ref", False)
    if b.events[src]["fields"]:
        t.reject([(t.d.hir, "field", [])], "missing field")
    for q in {src, j}:
        v = b.events[q]
        t.change(q, "store", dict(local=0, projection=[]))
        regions = b.raw["inferred" if v["loan"] is None else "indexed"]
        t.reject([(regions, str(v["region"]), "")], "missing region")
        if v["loan"] is not None:
            entry = b.raw["loans"][v["loan"]]
            t.reject([(entry, "place", dict(local=0, projection=[]))], "loan source")
    for q in {a, first}:
        t.change(q, "op", "Cast")
        t.change(q, "type", "Other")
    e = b.events[n]
    t.change(n, "copy_type", not e["copy_type"])
    t.change(n, "place", dict(e["place"], projection=["deref"]))
    t.change(n, "move_out", [])
    t.change(n, "type", "Other")
    t.change(n, "ordinal", 4)
    t.change(i, "aggregate", dict(b.events[i]["aggregate"], arity=17))
    t.change(i, "type", "Other")
    t.change(k, "callee", "other")
    t.change(k, "type", "Other")
    t.change(k, "successor", [0, 0])
    for fact in ("use", "product_expr", "member_expr"):
        t.reject([(t.d.hir, fact, [])], "missing " + fact)
        t.reject([(t.d.hir, fact, t.d.hir[fact] * 2)], "duplicate " + fact)


trial("assign_block_reborrow_1486", 3, 40, word="*r")
trial("assign_block_reborrow_1486", 4, 16, slot=10, closing=True)
trial("assign_branch_holder_1455", 3, 211)
trial("assign_branch_reborrow_holder_1482", 5, 43, word="0 arm")
trial("assign_branch_reborrow_holder_1482", 5, 60, word="requires mut on b")
trial("branch_holder_1435", 5, 10, word="c is true", closing=True)
trial("branch_holder_1435", 5, 27, slot=22, word="else branch", closing=True)
trial("known_bugs/1632_extend_field_loan", 7, 10, word="q.a")
trial("known_bugs/1823_shared_ref_of_mut_siblings", 17, 174)
trial("literal_holds_refs_1433", 3, 242, slot=244)
trial("p4_indexed_review", 32, 18, slot=20, word="*shared")
summary()
