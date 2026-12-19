"""Require return provenance, dot geometry, static guards and retained glue."""
from observe_case import Trial, only, replace, summary
from rv3_departures import routes
from rv3_link_o_sidereturns import path, run
from rv3_observe import READS
from rv3_paths import outcomes
from rv3_words import clauses
from static_cases import runtime_rejected

SIDE = "return on a side stroke"
ARM = "matched parameter return"
BOX = "Box destructor on a checked Boolean leg"


def check(prog, body, i, form, text, count, fixed=False):
    x = Trial(run, prog, body, i, expect=form)
    b = x.b
    e = b.events[i]
    assert len(x.claim[0]) == count
    t, = x.claim[1]
    pos = t[0]
    m = b.by_target[pos].m
    x.detach(0)
    x.wording(text, "When X", 0)
    x.wording(text, "On this path", 0)
    if fixed:
        x.reject([(b.d.hir, "literal", [])], "missing constant")
        runtime_rejected(x, text, "This path runs because the Boolean constant is false")
    for key, val in (("end", m.line + 1), ("endpoints", m.endpoints[::-1]), ("role", "line")):
        x.reject([(x.d.marks, pos, replace(m, **{key: val}))], key)
    for style, (start, length) in enumerate(t[1:]):
        parts = list(clauses(m.words[style]))
        got = parts[start:start + length]
        for alt in ([], got + got, got[:-1], ["On this path, " + word for word in got]):
            replacement = list(m.words)
            replacement[style] = " ".join(parts[:start] + alt + parts[start + length:])
            x.reject([(x.d.marks, pos, replace(m, words=replacement))], "occurrence " + str(style))
    wrong = dict(local=0, projection=[])
    if form != BOX:
        dep = only(routes(b.d, b.raw).origins(e["at"]))
        heading, via, leg = path(b, i, dep)
        x.change(via[0], "place", dict(local=1, projection=[]))
        x.reject([(b.d.hir, "leave", [])], "no return")
        x.reject([(b.site(via[0]), "callsite", [0, 1])], "other return")
        if leg:
            x.reject([(b.d.hir, "leg", [])], "missing arm")
            x.reject([(b.d.hir, "use", [])], "missing parameter")
            if "/" in leg:
                x.reject([(b.d.hir, "failure", [])], "missing failure")
                x.reject([(b.d.hir, "initializer", [])], "missing test input")
        else:
            group = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == m.id)
            circle = only(el for el in group if el.tag.rsplit("}", 1)[-1] == "circle")
            for field in ("cx", "cy"):
                x.reject([(circle.attrib, field, "1234")], "dot " + field)
            for mark, line in x.d.strokes:
                if mark.role == "branch_line" and mark.handle == m.handle and mark.lane == m.lane:
                    for field in ("x1", "x2", "y1", "y2"):
                        x.reject([(line.attrib, field, "9")], "stroke " + field)
            x.reject([(x.d.strokes, slice(None), [])], "no strokes")
    if m.column != "(temporary)":
        x.reject([(b.d.hir, "definition", [])], "no binding definition")
    for _, _, k, z, _ in outcomes(b, e["at"][0]):
        bb = b.blocks[k]
        x.reject([(bb, "checked_targets", [])], "unchecked branch")
        x.reject([(bb, "tested", wrong)], "other test")
        x.reject([(bb, "real", False)], "imaginary decision")
        x.reject([(b.blocks[z], "real", False)], "imaginary successor")
        test = only(b.peers(bb["end"], READS))
        x.change(test, "copy_type", False)
        x.change(test, "op", "Call")
        x.change(test, "place", wrong)
        j = only(b.defs[bb["tested"]["local"]])
        if j is not None:
            q = b.events[j]
            x.change(j, "type", "i32")
            if q.get("bool") is not None:
                x.change(j, "bool", not q["bool"])
            elif q["op"] == "Discriminant":
                x.change(j, "input", wrong)
                make = only(b.defs[q["input"]["local"]])
                x.reject([(b.blocks[b.events[make]["at"][0]], "lang", "Other")], "missing iterator next")
            elif q["k"] == "CallResult":
                x.change(j, "callee", "other")
            else:
                x.reject([(b.d.hir, "use", [])], "no Boolean use")
    if e["k"] == "DropSite":
        x.change(i, "drop_live", False)
        x.change(i, "glue", False)
        x.change(i, "tracked", False)
        x.change(i, "normal", [e["normal"][0], 1])
        x.change(i, "initialized", [])
        x.change(i, "glue_paths", [])
        x.change(i, "replace", not e["replace"])
        if form == BOX:
            x.wording("destructor", "constructor", 0)
            step = only(u for u in x.raw["runtime_graph"] if u["at"] == e["at"] and not u["cleanup"])
            x.reject([(step["box"], "method", "other")], "no Box destructor")
            if e["replace"]:
                x.reject([(b.d.hir, "operation", [])], "not an assignment")
                x.wording("old value", "new value", 0)
            else:
                x.wording("allocation", "value", 0)
        else:
            n = x.claim[0][1]
            runtime = b.events[n]
            op = only(u for u in x.raw["runtime"] if u["runtime"] == runtime["runtime"])
            step = only(u for u in x.raw["runtime_graph"] if u["bb"] == op["runtime"][0])
            for key, val in (("glue", False), ("place", wrong), ("type", "i32"), ("fields", ["x"])):
                x.reject([(op, key, val)], "runtime " + key)
            x.reject([(step, "op", "goto")], "missing drop")
            x.reject([(step, "cleanup", True)], "cleanup")
            x.wording("drop", "retain", 0)
    else:
        x.change(i, "place", wrong)
        x.wording("scope", "use", 0)
    return x


literal = "unreachable_return_after_break_1935"
edge = "When the Boolean constant tests false"
check(literal, 6, 46, SIDE, edge, 3, True)
check(literal, 6, 55, SIDE, edge, 3, True)
check("breakless_loop_return_1041", 6, 19, SIDE, "When c is false", 2)
for i in (75, 78):
    check("return_in_loop_1020", 5, i, SIDE, "On each pass where s.is_empty() is false", 2)
for i in (34, 128, 33):
    check("known_bugs/1796_dead_loan_maybe_repoint", 4, i, ARM, "When c is true and d is false", 1 if i == 33 else 2)
check("p4_conditional_joins", 11, 17, ARM, "When c is true", 1)
rebox = "rv3_issues/1743_return_if_rebox"
check(rebox, 3, 32, BOX, edge, 1, True)
check(rebox, 3, 15, BOX, "When the Boolean constant tests true and c is true", 1, True)
check("rv3_issues/1787_box_emptied_return_if", 3, 17, BOX, "When early is true and c is true", 1)
for i in (54, 56):
    x = Trial(run, literal, 6, i, expect=SIDE)
    assert len(x.claim[0]) == 3 and x.claim[0][-1] == i
    x.reject([(x.b.site(i), "ends_slot", 0)], "different storage end")
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(x.claim[0][0], "normal", [0, 0])
    x.wording("goes out of scope", "stays in scope", 0)
summary()
