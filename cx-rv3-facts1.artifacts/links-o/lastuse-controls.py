"""The last direct use of a reference variable, named by the variable.

Usage from the worktree: PYTHONPATH=$A:$O/links-o python3 $O/links-o/lastuse-controls.py TAG
"""
from observe_case import Trial, replace, summary
from rv3_link_o_lastuse import operand, run

WHY = "last direct use of the reference variable"


def explain_only(a, old, new, why):
    marks = a.d.marks
    a.reject([(marks, k, replace(marks[k], words=[marks[k].words[0].replace(old, new), marks[k].words[1]]))
              for k in carriers(a)], why)


def carriers(a):
    marks = a.d.marks
    first = marks[a.claim[1][0][0]]
    return [k for k, m in enumerate(marks) if m.line == first.line and m.words == first.words and m.hit]


def detach_all(a):
    marks = a.d.marks
    for attr, new in (("lane", "99999.1"), ("line", 99999), ("hit", None)):
        a.reject([(marks, k, replace(marks[k], **{attr: new})) for k in carriers(a)], attr)
    for k in carriers(a):
        if marks[k].binding:
            a.reject([(marks, j, replace(marks[j], binding=replace(marks[j].binding, local=0))) for j in carriers(a)],
                     "binding local")
            break


def common(a, name, other_local):
    detach_all(a)
    a.change(a.index, "also_defines", True)
    n, *rest = operand(a.b, a.index)
    use = a.b.events[n]
    if use["k"] != "ReferentWrite":
        a.change(n, "place", {"local": 0, "projection": []})
    if use["k"] == "Copy":
        a.change(n, "copy_type", False)
        a.change(n, "op", "Call")
    elif use["k"] == "ReferentWrite":
        a.change(rest[0], "place", {"local": 0, "projection": []})
    else:
        a.change(n, "store", {"local": 0, "projection": []})
        a.change(rest[0], "op", "Use")
    a.wording("ast direct use of " + name + ".", "ast direct use of " + name + " on both paths.")
    if len(carriers(a)) > 1:
        a.equivalent(0, "direct use of " + name + ".", "direct use of " + name + "x.")
    a.wording("direct use of " + name + ".", "direct use of " + name + "x.")
    a.wording("ast direct use of " + name, "ast direct read of " + name)
    explain_only(a, "This is the last", "This is not the last", "negated")
    explain_only(a, "This is the last", "In the else branch, this is the last", "path prefix")
    a.change(a.index, "place", {"local": a.b.events[a.index]["place"]["local"], "projection": ["deref"]})
    a.change(a.index, "place", {"local": other_local, "projection": []})
    marks = a.d.marks
    a.reject([(marks, k, replace(marks[k], role="arrow")) for k in carriers(a)], "role")
    a.reject([(marks, k, replace(marks[k], line=marks[k].line + 1)) for k in carriers(a)], "row")


a = Trial(run, "mem_swap_ref_vars_1230", 4, 32, expect=WHY)
common(a, "r1", 0)
a = Trial(run, "alias_d_via", 8, 32, expect=WHY)
common(a, "x", 0)
a = Trial(run, "known_bugs/1732_stored_loan_kinds", 20, 16, expect=WHY)
common(a, "p", 0)
a = Trial(run, "coerced_reborrow_arrow_926", 4, 22, expect=WHY)
common(a, "gm", 0)
a = Trial(run, "copy_write_contract_1966", 7, 78, expect=WHY)
common(a, "item", 0)
a = Trial(run, "alias_d_via", 8, 37, expect=WHY)
common(a, "v", 0)
summary()
