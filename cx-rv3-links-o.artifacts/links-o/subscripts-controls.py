"""Distinguish the receiver, the index key and the reference returned."""
from observe_case import Trial, only, replace, summary
from rv3_arguments import sole
from rv3_borrows import issue_store
from rv3_calls import call
from rv3_inventory import loc
from rv3_link_index import subscript
from rv3_link_index_comparisons import operand
from rv3_link_o_subscripts import run
from rv3_words import clauses


def check(program, owner, i, result, mode, cue=None):
    x = Trial(run, program, owner, i, expect="borrow of an indexing receiver " + mode)
    b = x.b
    q = subscript(b, result)
    assert q.loan == i and x.claim[0] == (i,)
    c = call(b, result)
    a, m = q.stage, q.moved
    e = b.events[i]
    l = e["place"]["local"]
    h = x.d.hir
    x.wording(q.text, "other[3]", 0)
    x.wording("borrow", "copy", 0)
    x.wording(q.text, "other[3]")
    x.wording("borrow", "copy")
    parent = b.by_target[x.claim[1][0][0]].m
    glyph = only(t for t in b.lines[parent.line] if t.m.role == "call" and t.m.handle == parent.handle)
    gm = glyph.m
    for key, alt in (("role", "arrow"), ("symbols", ("other", "")), ("binding", None), ("hit", None),
                     ("column", "other"), ("line", 999), ("lane", "999.1")):
        x.reject([(x.d.marks, glyph.target, replace(gm, **{key: alt}))], "call " + key)
    node = only(el for el in x.d.panel.iter() if el.get("data-rv-id") == gm.id)
    for key in ("x", "y", "data-hash", "data-rv-line", "data-tooltip-text", "data-tooltip-brief"):
        x.reject([(node.attrib, key, "99999")], "contributing glyph " + key)
    for k, (p, *spans) in enumerate(x.claim[1]):
        t = b.by_target[p]
        mark = t.m
        x.detach(k)
        if cue:
            x.wording(cue, "When another test holds", k)
            x.wording(cue, "On this path", k)
        for prop, val in (("end", mark.line + 1), ("endpoints", mark.endpoints[::-1]), ("role", "arrow")):
            x.reject([(x.d.marks, p, replace(mark, **{prop: val}))], prop)
        for style, (j, size) in enumerate(spans):
            assert size == 1
            lines = list(clauses(mark.words[style]))
            for replacement in ([], [lines[j]] * 2, ["When something else holds, " + lines[j]]):
                words = list(mark.words)
                words[style] = " ".join(lines[:j] + replacement + lines[j + 1:])
                x.reject([(x.d.marks, p, replace(mark, words=words))], "occurrence " + str(style))
    x.reject([(h, "operation", [v for v in h["operation"] if v != q.op])], "lost operation")
    x.reject([(h, "operation", h["operation"] + [q.op])], "ambiguous HIR index")
    x.reject([(h, "use", [])], "no use")
    x.reject([(h, "use", h["use"] * 2)], "ambiguous use")
    x.reject([(b.v[l], "guard_ref", True)], "guard view")
    x.reject([(c.block, "method", False)], "not a method")
    x.reject([(c.block, "call_source", "Normal")], "not overloaded")
    x.reject([(c.block, "real", False)], "imaginary call")
    for arg in c.block["arguments"]:
        x.reject([(arg, "span", list(q.op[:2]))], "wrong compiler operand")
        x.reject([(arg, "macros", [[999, "other"]])], "expanded operand")
    for j in (i, result):
        x.reject([(b.site(j), "macros", [[999, "other"]])], "expanded instruction")
        x.reject([(b.site(j), "callsite", [0, 1])], "remapped instruction")
    x.change(i, "kind", "Shared" if q.mutable else "Mut { kind: Default }")
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(i, "fields", ["another"])
    x.change(a, "op", "Use")
    x.change(a, "auto_ref", False)
    x.change(a, "type", "&Other")
    x.change(m, "ordinal", 2)
    x.change(m, "move_out", [])
    x.change(m, "type", "&Other")
    x.change(m, "copy_type", q.mutable)
    x.change(result, "arity", 1)
    x.change(result, "callee", "std::ops::Index::index" if q.mutable else "std::ops::IndexMut::index_mut")
    x.change(result, "place", dict(local=0, projection=[]))
    x.change(result, "type", "&Other")
    x.change(result, "successor", [0, 0])
    if e["loan"] is not None:
        loan = b.raw["loans"][e["loan"]]
        x.reject([(loan, "store", dict(local=0, projection=[]))], "different loan slot")
        x.reject([(loan, "at", b.events[m]["at"])], "later issue")
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    for j in (i, result):
        x.reject([(regions, str(e["region"]), loc(b.events[j]["at"]) + "}")], "truncated region")
    if 2 in c.args:
        arg = c.args[2]
        origin = b.definition(arg)
        x.change(arg, "ordinal", 1)
        x.change(arg, "move_out", [])
        x.change(arg, "type", "Other")
        x.reject([(b.site(origin), "span", list(q.op[:2]))], "key definition")
    else:
        x.reject([(h, "literal", [])], "literal key")
    if mode == assertion:
        _, _, via = operand(b, q)
        j, pack, left, right, test = via
        x.reject([(h, "leg", [])], "no expansion legs")
        x.change(j, "place", b.events[result]["place"])
        x.change(pack, "aggregate", None)
        x.change(left, "move_out", [])
        x.change(right, "ordinal", 0)
        x.change(test, "type", "usize")
        if e["fields"]:
            x.reject([(h, "field", [])], "projected source")
    if mode == holder:
        j = sole(b, result, {"Borrow"})
        w = issue_store(b, j)
        name = b.root(b.events[j]["store"]["local"])
        x.wording("to supply " + name + ".", "to supply someone else.", 0)
        x.wording("reference", "copy", 1)
        x.reject([(h, "address", [])], "without address")
        x.reject([(h, "initializer", [])], "without initializer")
        x.reject([(h, "binding", [])], "missing binding")
        x.reject([(h, "definition", [])], "unknown declaration")
        x.change(j, "place", b.events[result]["place"])
        x.change(j, "kind", "Shared" if q.mutable else "Mut { kind: Default }")
        x.change(j, "store", e["store"])
        x.change(w, "op", "Use")
        x.reject([(b.site(j), "macros", [[999, "another"]])], "macro result")
        if program == "write_through_mut_ref_to_ref_897":
            x.change(36, "place", b.events[j]["store"])


direct = "through a reference"
assertion = "in an assertion operand"
holder = "into an explicit reference"
check("fn_ret_ref_mut", 3, 1, 5, direct)
check("index_reborrow_through_ref", 4, 36, 38, direct)
check("known_bugs/1123_self_reslice", 3, 19, 23, direct)
check("fubatch1_loop_exit_lines", 4, 22, 26, direct, "When (i >= words.len()) is false")
check("fubatch1_loop_exit_lines", 4, 43, 49, direct, "When (i >= words.len()) is false")
check("return_elem_reborrow", 7, 15, 21, direct)
check("combos/labeled_loop_borrow_released_on_break_outer", 3, 37, 41, direct, "On each pass")
check("known_bugs/projected_receiver_loans_1898", 3, 28, 30, assertion)
check("known_bugs/projected_receiver_loans_1898", 6, 108, 110, assertion)
check("p4_iterator_storage", 28, 59, 61, assertion)
check("edition2024/progen_1906_2711_09_borrow_kind_mismatch", 3, 1, 3, holder)
check("edition2024/rv3_1969_00030", 15, 29, 32, holder)
check("known_bugs/1686_let_else_unused_ref", 3, 41, 43, holder, "When Rust matches None")
check("write_through_mut_ref_to_ref_897", 8, 20, 23, holder)
summary()
