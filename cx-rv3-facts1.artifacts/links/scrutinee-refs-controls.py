"""A whole binding takes precisely the address used as its scrutinee."""
from observe_case import Trial, replace, summary
from rv3_borrows import issued
from rv3_link_scrutinee_refs import scrutinee_refs


def check(f, o, n):
    t = Trial(scrutinee_refs, f, o, n)
    b = t.b
    i, j = t.claim[0][:2]
    a = b.definition(j)
    q = issued(b, a)
    for ix, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(ix)
        m = b.by_target[target].m
        for key, val in (("end", m.line + 1), ("role", "title"),
                         ("symbols", ("other", "")), ("endpoints", (None, None))):
            t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
        for style, (at, _) in enumerate(bounds):
            words = list(m.words)
            cue, text = b.by_target[target].words[style][at]
            words[style] = words[style].replace(cue + text, "Other event.")
            t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
        if ix:
            t.reject([(b.d.tokens, m.handle, set())], "no binding token")
    for key in ("address", "definition", "use"):
        t.reject([(b.d.hir, key, [])], key)
    for key in {"single match arm": ("match", "leg"), "if binding": ("test", "if"),
                "while binding": ("cycle", "test", "while_pattern", "leg"),
                "let-else binding": ("initializer", "failure")}[t.claim[2].split(" to ")[-1]]:
        t.reject([(b.d.hir, key, [])], "missing " + key)
    t.reject([(b.site(i), "callsite", [3, 5])], "pattern callsite")
    t.reject([(b.site(a), "callsite", [3, 5])], "address callsite")
    v = b.v[b.events[i]["place"]["local"]]
    t.reject([(v["pattern"], "span", [7, 8])], "whole pattern")
    t.reject([(v, "guard_ref", True)], "guard")
    t.reject([(v, "immutable_ref", not v["immutable_ref"])], "binding kind")
    t.change(i, "type", "u8")
    t.change(i, "unsize_slice", True)
    t.change(j, "copy_type", not b.events[j]["copy_type"])
    t.change(j, "ordinal", 2)
    if b.events[j]["k"] == "Move":
        t.change(j, "move_out", [])
        t.reject([(b.d.hir, "editable", [])], "mut requirement")
    t.change(a, "auto_ref", True)
    t.change(a, "type", "u8")
    t.change(q, "store", b.events[i]["place"])
    loan = b.raw["loans"][b.events[q]["loan"]]
    t.reject([(loan, "place", b.events[i]["place"])], "loan input")
    t.reject([(t.raw["indexed"], str(b.events[q]["region"]), "")], "missing region")
    if b.events[q]["fields"]:
        t.reject([(b.d.hir, "field", [])], "field identity")
        t.change(q, "fields", ["other"])
    return t


many = "known_bugs/1638_borrow_ref_scrutinee"
check(many, 3, 5).wording("reference to r", "reference to n", 2)
check(many, 3, 31)
check(many, 3, 43)
check(many, 3, 60)
check(many, 3, 82)
check(many, 7, 10).wording("h.r", "h.other", 0)
check("match_on_borrow_binding_1235", 5, 5)
check("match_on_borrow_binding_1235", 5, 56)
check("match_on_borrow_binding_1235", 5, 277)
check("ref_column_styles_1860", 3, 5)
check("rv3_issues/1811_irrefutable_while_let", 3, 5)
summary()
