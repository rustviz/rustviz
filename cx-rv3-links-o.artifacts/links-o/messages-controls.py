"""Require the macro expansion, exact Ref chain, argument and actual exit."""
from observe_case import Trial, only, replace, summary
from rv3_borrows import issue_store, macro_call
from rv3_link_o_messages import delivery, run
from rv3_words import clauses


def check(name, owner, index, fn, *, borrow=None, head=None):
    x = Trial(run, name, owner, index, expect="message reference for " + fn)
    b = x.b
    i = index if borrow is None else borrow
    q = b.events[i]
    _, via, n = delivery(b, i, macro_call(b, i))
    assert x.claim[0][0] == i
    assert index == i or n == index and b.reasons[i] == b.reasons[n]
    t = x.claim[1][0][0]
    m = b.by_target[t].m
    a, sent = via[0], via[-1] if n is None else via[-2]
    arg = b.events[sent]
    bb = b.blocks[arg["at"][0]]
    x.detach(0)
    x.wording("immutable" if fn == "panic_display" else "immutably", "mutably", 0)
    x.wording(macro_call(b, i)[1] + "!", "other!", 0)
    if head:
        x.wording(head, "On this path", 0)
    for prop, val in (("role", "arrow"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1])):
        x.reject([(x.d.marks, t, replace(m, **{prop: val}))], prop)
    for _, ex, br in x.claim[1]:
        for style, (k, count) in enumerate((ex, br)):
            for j in range(k, k + count):
                seq = list(clauses(m.words[style]))
                for changed in ([], ["On this path, " + seq[j]]):
                    text = list(m.words)
                    text[style] = " ".join([*seq[:j], *changed, *seq[j+1:]])
                    x.reject([(x.d.marks, t, replace(m, words=text))], "single clause " + str(style))
    for tag in ("binding", "definition"):
        x.reject([(x.d.hir, tag, [])], tag)
    x.reject([(b.v[q["place"]["local"]], "guard_ref", True)], "guard")
    x.change(i, "kind", "Mut { kind: Default }")
    x.change(i, "store", dict(local=0, projection=[]))
    if q["loan"] is not None:
        x.change(i, "region", 999999)
    x.change(a, "op", "Use")
    x.change(a, "type", "&Other")
    x.reject([(b.site(i), "macros", [])], "lost expansion")
    x.reject([(b.site(i), "callsite", [0, 1])], "other invocation")
    x.reject([(b.site(i), "lowering", ["invented"])], "other lowering")
    x.reject([(b.blocks[q["at"][0]], "real", False)], "unreachable issue")
    x.reject([(b.site(sent), "macros", [])], "different call expansion")
    x.reject([(bb, "callee", "other")], "different callee")
    x.reject([(bb, "arguments", [])], "no arguments")
    x.reject([(bb, "call_source", "OverloadedOperator")], "other call source")
    x.reject([(bb, "cleanup", True)], "unwind call")
    x.change(sent, "ordinal", 0)
    x.change(sent, "move_out", [])
    x.change(sent, "type", "&Other")
    if q["loan"] is not None:
        x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "other lending place")
        x.reject([(b.raw["indexed"], str(q["region"]), "")], "lost indexed region")
    else:
        x.reject([(b.raw["inferred"], str(q["region"]), "")], "lost inferred region")
    if fn == "panic_display":
        j, w = via[1:3]
        assert issue_store(b, j) == w
        x.change(j, "place", q["store"])
        x.change(j, "kind", "Mut { kind: Default }")
        issue = only(e for e in b.raw["events"] if e == b.events[j])
        regions = b.raw["inferred"]
        x.reject([(b.raw, "inferred", {**regions, str(q["region"]): regions[str(issue["region"])]}),
                  (issue, "region", q["region"])], "same region as parent")
        x.change(w, "op", "Use")
        x.change(w, "type", "&Other")
    else:
        first, _, elem, _, arg1, trait, unit, _, parent, _, child, _, data, fmt = via[1:15]
        x.change(first, "ordinal", 999)
        x.change(elem, "place", q["place"])
        x.change(arg1, "ordinal", 0)
        x.change(trait, "callee", "new_debug")
        x.change(unit, "ordinal", 999)
        x.change(parent, "kind", "Mut { kind: Default }")
        x.change(child, "place", q["store"])
        x.change(data, "ordinal", 0)
        x.change(fmt, "callee", "other")
    if n is None:
        assert x.claim[0] == (i,)
        x.reject([(bb, "panic", False)], "non-panic")
        x.reject([(bb, "panic_target", "other")], "other panic")
        x.reject([(bb, "targets", [[0, 0]])], "normal target")
    else:
        x.change(via[-1], "callee", "other")
        if q["loan"] is not None:
            x.change(n, "successor", [0, 0])
            x.change(n, "imaginary", True)
            x.change(n, "place", q["store"])
        x.wording("ends", "starts", 1)
        if q["loan"] is not None:
            x.reject([(b.raw, "region_exits", [v for v in b.raw["region_exits"]
                                               if v != [b.events[n]["successor"], q["loan"]]])], "lost exit")


check("borrow_ends_from_facts_review", 5, 1, "panic_display")
check("diverging_field_holder_1884", 15, 8, "panic_display")
check("let_copy_assigned_after_return_930", 4, 5, "panic_display", head="When c is true")
check("let_else_exit_drops_906", 7, 5, "panic_display", head="When Rust matches Err")
check("unwind_paths_1884", 7, 26, "panic_display")
check("exit_panic_drops", 4, 14, "panic_fmt", head="In the 0 arm")
check("combos/diverging_arm_using_borrow_allows_mutation_after_if", 3, 22, "panic_fmt", head="When bad is true")
check("derive_debug", 7, 7, "write_fmt")
check("macro_write_assert_eq", 5, 11, "write_fmt")
check("fmt_macro_args_824", 4, 349, "write_fmt", borrow=306)
check("fmt_macro_args_824", 4, 364, "write_fmt")
check("hide_items_814", 11, 48, "write_fmt", borrow=9)
summary()
