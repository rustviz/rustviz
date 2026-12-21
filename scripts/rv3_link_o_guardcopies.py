"""A guard views the matched scalar before a copy initializes its binding.

Check the actual view, the Copy on success and the two different NLL
exits. The lender can be named on the binding's dot or have its own
guard lanes. Neither the copy nor the arm label describes a loan end.
"""
from rv3_borrows import edge_matches
from rv3_contact import resolved_use
from rv3_inventory import loc
from rv3_link_branch_ends import names
from rv3_link_call_ends import continuous
from rv3_link_guard_slots import view_pair
from rv3_link_o_guardfallback import alternatives, arms, checked
from rv3_link_o_guardvalues import established
from rv3_link_o_projections import binding
from rv3_link_possible import origin
from rv3_observe import READS, only
from rv3_paths import outcomes
from rv3_transfers import using


def lender(b, pair, arm):
    i, _, g, name, put, read = pair
    p = b.events[i]["place"]
    l = p["local"]
    v = b.v[l]
    if (p["projection"] or not v["user"] or v["guard_ref"] or v["ty"] != "i32" or not v["copy_type"]
            or b.events[read]["k"] != "Copy" or b.events[read]["type"] != v["ty"]
            or b.events[put]["type"] != v["ty"] or list(g[7:9]) != b.site(i)["span"]):
        return
    # A skipped declaration may have no column. Still require its unique
    # debug source and the exact HIR use and definition of the scrutinee.
    h = only(h for h in b.d.hir["use"] if h[4] == b.owner and arm[4] < h[0] < h[1] < arm[8])
    if not h:
        return
    key = b.d.by_definition.get((b.body, *h[5:7]))
    desc = only(v["names"])
    if (not binding(b, key, l) or not desc or desc["place"] != p or desc["name"] != key.name
            or key.name == name or key.name != h[-1] or desc["source"] != v["source"]
            or v["source"]["span"] != list(h[5:7]) or v["source"]["macros"]
            or b.d.source[arm[4]:h[0]].strip() != b"match" or b.d.source[h[1]:arm[8]].strip() != b"{"
            or b.d.source[h[0]:h[1]].decode() != key.name):
        return
    return key


def condition(b, pair, read, w):
    i, a, g, name, put, _ = pair
    op = b.events[w]
    if b.site(read) != b.site(w) or list(g[:2]) != b.site(w)["span"]:
        return
    if op["constant"]:
        if (op["op"] == "Use" and op["bool"] is False and b.source(w) == "false"
                and only(v for v in b.d.hir["literal"] if v[4] == b.owner and v[:4] == g[:4])
                and not list(b.peers(op["at"], READS))):
            return "the Boolean constant tests false", "the Boolean constant tests true", []
        return
    h = only(v for v in b.d.hir["operation"] if v[4] == b.owner and v[:4] == g[:4] and v[-1] == "binary")
    r = only(b.peers(op["at"], READS))
    if (r is None or not h or h[6] != g[0] or h[11] != g[1] or op["op"] != "Operator"
            or op["operator"] != "Gt" or b.d.source[h[7]:h[10]].strip() != b">"
            or not only(v for v in b.d.hir["literal"] if v[4] == b.owner and v[:4] == h[10:14])
            or b.d.source[h[10]:h[11]] != b"0" or b.source(w) != name + " > 0"):
        return
    e = b.events[r]
    u = b.definition(r)
    if (e["k"] != "Move" or e["ordinal"] or not e["move_out"] or not e["copy_type"] or e["op"] != "Operator"
            or e["type"] != "i32" or e["place"]["projection"] or b.site(r) != b.site(w) or u is None):
        return
    copy = using(b, u)
    place = b.events[put]["place"]
    if (copy is None or b.events[u]["op"] != "Use" or b.events[u]["type"] != e["type"]
            or b.events[copy]["k"] != "Copy" or not b.events[copy]["copy_type"] or b.events[copy]["ordinal"]
            or b.events[copy]["type"] != e["type"] or not b.reaches(a, copy)
            or b.events[copy]["place"] != dict(b.events[i]["store"], projection=["deref"])
            or b.site(u) != b.site(copy) or list(h[6:8]) != b.site(copy)["span"]
            or not resolved_use(b, place["local"], b.site(copy)["span"], True)):
        return
    return "(" + b.source(w) + ") is false", b.source(w), [r, u, copy]


def exits(b, pair, legs):
    i, a, g, _, put, _ = pair
    q = b.events[i]
    k = q["at"][0]
    start = only(b.pred.get((k, 0), ()))
    if not start or not checked(b, start[0]) or outcomes(b, k) or not (gate := alternatives(b, k, False)):
        return
    yes, no, (read, w) = gate
    enter = b.blocks[start[0]]
    other = only(p for p in enter["checked_targets"] if p != [k, 0])
    back = b.blocks[no[3]]
    if (not other or other[1] or not checked(b, other[0]) or enter["targets"] != [[k, 0]]
            or enter["checked_targets"] != [[k, 0], other] or b.sites[loc(start)]["span"] != list(g[7:9])
            or back["targets"] != [other] or back["checked_targets"] != [other]
            or b.pred.get(tuple(other)) != {tuple(back["end"])} or b.sites[loc(back["end"])]["span"] != list(g[:2])
            or b.events[put]["at"][0] != yes[3]):
        return
    bb = b.blocks[k]
    for case, leg in zip((yes, no), legs, strict=True):
        side = case[3]
        if b.pred.get((side, 0)) != {tuple(bb["end"])} or outcomes(b, side) != [case]:
            return
        block = b.blocks[side if case == yes else other[0]]
        x, y = b.sites[loc(block["end"])]["callsite"]
        if block["targets"] != block["checked_targets"] or not leg[0] <= x < y <= leg[1]:
            return
    ends = [j for j in b.kind["LoanEnd"] if edge_matches(b, i, j)]
    if (len(ends) != 2 or any(b.rows[j]["rule"] or not continuous(b, i, j)
                             or "" not in names(b, i, j) for j in ends)):
        return
    fail = only(j for j in ends if b.events[j]["at"] == bb["end"] and b.events[j]["successor"] == [no[3], 0])
    if fail is None or origin(b, i, fail) != [i, a]:
        return
    passed = next(j for j in ends if j != fail)
    active, step = b.events[passed]["at"]
    if (active != yes[3] or b.events[passed]["successor"] != [active, step + 1]
            or b.events[put]["at"] != [active, step + 2] or b.site(passed)["span"] != [g[1] - 1, g[1]]
            or b.site(passed)["macros"] or b.sites[loc((active, step + 1))]["span"] != list(g[7:9])
            or not (test := condition(b, pair, read, w))):
        return
    negative, positive, trail = test
    return fail, passed, negative, positive, [read, w, *trail]


def dot(b, local, g, side, words):
    lane = "" if side is None else f"{g[5]}.{side}"
    for t in b.participants[local]:
        m = t.m
        key = m.binding
        if (not m.hit or m.role != "dot" or m.endpoints != (m.handle, None) or m.line != g[2] or m.end != g[2]
                or m.lane != lane or b.d.stroke_lanes.get(m.id, "") != lane or not b.d.on_branch(m)
                or not binding(b, key, local, guard=side is None) or m.column != key.name
                or b.binding(m, m.handle) != key or b.d.chosen.get(m.handle) != key
                or (key.start, key.stop) not in b.d.tokens[m.handle] or t.words != words):
            continue
        yield t


def captions(b, pair, key, negative, positive):
    i, _, g, name, put, _ = pair
    src = key.name
    stem = "the immutable borrow of " + src + " ends"
    heads = ["When " + s + ", " for s in (negative, positive)]
    start = "The guard borrows " + src + " immutably"
    limit = "You can’t reassign " + src + " during the guard."
    if positive == "the Boolean constant tests true":
        # The conditional text describes both MIR edges of the literal
        # guard. Only the success caption conditions the following Copy.
        success = [("If it succeeds, ", name + " gets a copy of " + src + ".")]
        left = [[("", start + "."), ("", limit), *success, (heads[1], stem + " here.")],
                [("", "The guard’s immutable borrow prevents reassigning " + src + "."),
                 *success, (heads[1], stem + ".")]]
        right = [[(heads[0], stem + tail)] for tail in (" here.", ".")]
        a, z = (only(dot(b, key.local, g, s, words)) for s, words in enumerate((left, right)))
        if a and z and a.m.handle == z.m.handle:
            return [(a.target, [0, 2], [0, 1]), (z.target, [0, 1], [0, 1]), (a.target, [3, 1], [2, 1])]
        return
    prefix = "In the " + name + " if " + positive + " arm, "
    start += " for " + name
    ends = [[(h, stem + tail) for h in heads] for tail in (" here.", ".")]
    ex = [(prefix, name + " now holds a copy of " + src + "."), (prefix, name + " goes out of scope."),
          ("", start + "."), ("", limit), *ends[0], (prefix, "this copies the value in " + src + "."),
          (prefix, "this provides a copy of " + src + " for " + name + ".")]
    br = [(prefix, name + " gets a copy of " + src + "."), (prefix, name + " leaves scope."),
          ("", start + ", preventing reassignment."), *ends[1], (prefix, "copy from " + src + "."),
          (prefix, "a copy of " + src + " supplies " + name + ".")]
    slot = b.events[put]["place"]["local"]
    t = only(dot(b, slot, g, None, [ex, br]))
    if t and t.m.binding in b.d.equivalent.get((b.body, *g[7:9]), ()):
        return [(t.target, [2, 2], [2, 1]), (t.target, [4, 1], [3, 1]), (t.target, [5, 1], [4, 1])]


def run(b):
    for v in b.kind["GuardView"]:
        pair = view_pair(b, v)
        if not pair or not (arm := established(b, pair)) or not (key := lender(b, pair, arm)):
            continue
        i, a, g, _, put, read = pair
        if (not (legs := arms(b, g)) or legs[0] != arm or not (result := exits(b, pair, legs))):
            continue
        fail, passed, negative, positive, trail = result
        if hits := captions(b, pair, key, negative, positive):
            ids = [i, fail, passed]
            reasons = ["guard borrows the scalar before its binding is copied",
                       "guard loan ends when the guard is false", "guard loan ends before the successful copy"]
            for n, hit, reason in zip(ids, hits, reasons, strict=True):
                if not b.rows[n]["rule"] and not b.reasons[n]:
                    b.record([n], [hit], reason, via=[v, a, put, read, *trail, *(j for j in ids if j != n)])
