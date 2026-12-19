"""Challenge both ends of each transfer, including each repeated occurrence."""
from observe_case import Body, Trial, counts, only, pointer_targets, replace, summary
from rv3_inventory import loc
from rv3_link_o_readargs import recipient, route, run, wording
from rv3_words import clauses


def remove_each(x, t, g, texts):
    """Remove each of the two equal receipts from both views of the same hover."""
    b = x.b
    marks = b.d.marks
    for style, text in enumerate(texts):
        for k in range(2):
            pos = x.claim[1][k][1 + style][0]
            old = [(u.target, u.m) for u in (t, g)]
            try:
                for target, m in old:
                    words = list(m.words)
                    parts = list(clauses(words[style]))
                    assert parts.pop(pos) == text and parts.count(text) == 1
                    words[style] = " ".join(parts)
                    marks[target] = replace(m, words=words)
                isolated = x.read()
                x.d.departures = {}
                joint = Body(x.d, x.raw, list(pointer_targets(x.d)))
                joint.prove()
                for test in (isolated, joint):
                    assert all(not test.reasons[j] for j in x.claim[0]), (x.d.name, b.body, style, pos, test.reasons)
                    counts["missing copy " + str(k) + " in style " + str(style)] += 1
            finally:
                for target, m in old:
                    marks[target] = m


def check(prog, body, i, kind, subject):
    paired = kind == "successive"
    why = "successive inputs from a reassigned reference" if paired else "named input borrow via " + kind
    x = Trial(run, prog, body, i, expect=why)
    b = x.b
    form, dest, seq, c = route(b, i)
    assert form == kind
    a, n = seq[1], seq[-1]
    pos = b.events[n]["ordinal"]
    _, arg, raw = recipient(b, c, pos)
    e = b.events[i]
    l = e["place"]["local"]
    wrong = dict(local=0, projection=[])
    hit = x.claim[1][0]
    p = hit[0]
    t = b.by_target[p]
    mark = t.m
    x.detach(0)
    x.wording("borrow of", "copy of", 0)
    x.wording(dest, "z in " + c.function, 0)
    x.wording(" in " + c.function, " in other", 0)
    x.wording("of " + subject, "of another", 0)
    for key, val in (("end", mark.line + 1), ("endpoints", mark.endpoints[::-1]), ("role", "arrow")):
        x.reject([(x.d.marks, p, replace(mark, **{key: val}))], key)
    g = only(u for u in b.lines[mark.line] if u.m.role == "call" and u.m.handle == mark.handle)
    for key, val in (("hit", None), ("column", "other"), ("lane", "9.1"),
                     ("line", mark.line + 1), ("role", "dot"), ("binding", None)):
        x.reject([(x.d.marks, g.target, replace(g.m, **{key: val}))], "glyph " + key)
    node = only(el for el in x.d.panel.iter() if el.get("data-rv-id") == g.m.id)
    for key in ("data-hash", "data-rv-line", "data-tooltip-text", "data-tooltip-brief"):
        x.reject([(node.attrib, key, "999")], "physical " + key)
    for style, (start, length) in enumerate(hit[1:]):
        parts = list(clauses(mark.words[style]))
        assert length == 1
        for replacement in ([], [parts[start]] * 2, ["When x is true, " + parts[start]]):
            words = list(mark.words)
            words[style] = " ".join(parts[:start] + replacement + parts[start + 1:])
            x.reject([(x.d.marks, p, replace(mark, words=words))], "occurrence " + str(style))
    h = x.d.hir
    for what in ("application", "argument", "parameter", "use", "binding", "definition"):
        x.reject([(h, what, [])], "no " + what)
    x.reject([(h, "parameter", h["parameter"] * 2)], "ambiguous formal")
    x.reject([(raw, "name", "another")], "callee identity")
    x.reject([(arg, "names", [])], "unnamed formal")
    x.reject([(arg, "user", False)], "anonymous formal")
    x.reject([(arg, "ty", "Another")], "formal type")
    x.reject([(arg["source"], "span", [0, 1])], "parameter site")
    x.reject([(b.v[l], "guard_ref", True)], "guard reference")
    x.reject([(b.site(i), "macros", [[123, "other"]])], "macro")
    x.reject([(b.site(i), "callsite", [0, 1])], "other expression")
    x.reject([(c.block, "real", False)], "imaginary call")
    x.reject([(c.block, "checked", [])], "unchecked call")
    x.reject([(c.block, "call_source", "OverloadedOperator")], "implicit call")
    x.reject([(c.block["arguments"][pos - 1], "span", [0, 1])], "operand span")
    x.change(i, "place", wrong)
    x.change(i, "store", wrong)
    x.change(i, "kind", "Shared" if e["kind"] != "Shared" else "Mut { kind: Default }")
    x.change(a, "op", "Use")
    x.change(a, "auto_ref", not b.events[a]["auto_ref"])
    x.change(a, "type", "&Other")
    x.change(n, "place", wrong)
    x.change(n, "ordinal", 0)
    x.change(n, "type", "&Other")
    x.change(n, "move_out", [])
    x.change(n, "copy_type", not b.events[n]["copy_type"])
    x.change(c.result, "arity", 0)
    x.change(c.result, "callee", "other")
    x.change(c.result, "successor", [0, 0])
    if e["loan"] is not None:
        loan = x.raw["loans"][e["loan"]]
        for prop in ("place", "store"):
            x.reject([(loan, prop, wrong)], "loan " + prop)
        x.reject([(loan, "at", b.events[n]["at"])], "later issue")
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    for z in (i, n):
        x.reject([(regions, str(e["region"]), loc(b.events[z]["at"]) + "}")], "truncated region")
    if form == "field":
        x.reject([(h, "field", [])], "field HIR")
        x.change(i, "fields", ["another"])
        x.change(i, "place", dict(local=l, projection=[{"field": 9}, "deref"]))
        x.change(i, "place", dict(local=l, projection=e["place"]["projection"][:1]))
    elif form == "indirect":
        x.change(i, "place", dict(local=l, projection=["deref"]))
        x.reject([(b.v[l], "ty", "&Other")], "changed indirection")
    elif form == "address":
        x.reject([(c.block, "method", False)], "lost receiver")
        x.change(seq[2], "place", wrong)
        x.change(seq[3], "op", "Use")
        x.reject([(h, "address", [])], "missing address")
    elif form == "address passed by value":
        x.reject([(arg, "ref", True)], "concrete Reference")
        x.reject([(raw["source"], "callsite", [0, 1])], "generic site")
        x.reject([(h, "address", [])], "missing address")
    else:
        assert paired and len(x.claim[0]) == 2
        for j in x.claim[0]:
            _, _, steps, other = route(b, j)
            x.change(j, "place", wrong)
            x.change(steps[1], "op", "Use")
            x.change(steps[-1], "ordinal", 0)
            x.change(other.result, "callee", "other")
        via = b.placements[b.reasons[i][0]]["via"]
        last = [j for j in via if b.events[j]["k"] == "ReferenceLastUse"]
        assert len(last) == 2
        for j in last:
            x.change(j, "also_defines", True)
        reset = only(j for j in via if b.events[j]["k"] == "Assignment" and b.events[j]["place"]["local"] == l
                     and b.site(last[0])["span"][1] <= b.site(j)["span"][0])
        assert reset is not None
        x.change(reset, "place", wrong)
        x.reject([(b.site(reset), "span", [0, 1])], "lost reassignment")
        remove_each(x, t, g, wording(b, i, kind, dest, subject))


check("borrow_struct_overwrite_call", 22, 12, "field", "*hold.r")
check("repoint_review", 13, 55, "field", "*h.sibling")
check("repoint_review", 17, 40, "field", "*h.r")
check("double_deref_receiver_952", 12, 1, "indirect", "**d")
check("method_arg_unnamed_receiver", 8, 14, "address", "&t")
check("rv3_issues/1732_receiver_store_two_args", 11, 16, "address", "&b")
value = "address passed by value"
check("closure_value_not_resource", 6, 25, value, "pr")
check("generic_by_value_ref", 5, 1, value, "s")
check("edition2024/rv3_1969_00000", 10, 3, value, "s")
check("rv3_issues/1635_transitive_outlives", 7, 1, value, "a")
check("rv3_issues/1790_boxed_fresh_value_b", 7, 1, value, "a")
check("repoint_occurrences", 4, 23, "successive", "*r")
for k, i in [(6, 43), (7, 52), (9, 66), (23, 25)]:
    check("repoint_review", k, i, "successive", "*r")
summary()
