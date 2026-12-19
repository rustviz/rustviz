"""The last direct uses of two successive values of one reference.

Prove the reads and the intervening assignment together. Each use
must have its own reaching definition, resolved HIR occurrence and
last-use event. The two differently worded receipts are a pair.
"""
from collections import defaultdict

from rv3_borrows import erased, issued
from rv3_contact import column, on_site, qualifier, resolved_use
from rv3_link_branch_ends import decision
from rv3_link_issuance import reference
from rv3_link_o_boxonly import contrary
from rv3_link_o_lastuse import operand
from rv3_link_o_projections import binding
from rv3_link_o_repeated import linear
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row
from rv3_transfers import using
from rv3_writes import written


def version(b, n, l):
    e = b.events[n]
    v = b.v[l]
    s = b.site(n)
    at = e["at"]
    if (e["also_defines"] or b.rows[n]["rule"] or b.rows[n]["lane"] != "normal"
            or not b.blocks[at[0]]["real"] or b.blocks[at[0]]["cleanup"] or contrary(b, n)
            or s["macros"] or s["lowering"] or s["span"] != s["callsite"]
            or not resolved_use(b, l, s["span"], True) or not (use := operand(b, n))):
        return
    j = use[0]
    op = b.events[j]
    if b.site(j) != s:
        return
    if op["k"] == "Copy":
        dest = only(b.peers(at, "Assignment"))
        if (dest is None or not v["immutable_ref"] or op["place"] != e["place"]
                or erased(op["type"]) != v["ty"] or using(b, dest) != j
                or b.events[dest]["place"] == e["place"]):
            return
        use.append(dest)
    elif (op["k"] not in {"Borrow", "Reservation"} or op["place"]["projection"] != ["deref"]
          or reference(b, j) != use[1]):
        return
    w = only(h for h in b.defs[l] if b.events[h]["place"] == e["place"] and b.reaches(h, n))
    if w is None:
        return
    store = b.events[w]
    if (store["k"] != "Assignment" or erased(store["type"]) != v["ty"]
            or store["successor"] is not None or b.site(w)["macros"]):
        return
    # A deleted or retargeted MIR write can leave an older value as
    # the only apparent definition. Check the written assignments too.
    end = b.site(w)["span"][1]
    if (end > s["span"][0] or any(h[4] == b.owner and h[-1] == "assign"
                                and end <= h[0] < h[1] <= s["span"][0]
                                and resolved_use(b, l, list(h[6:8]), True) for h in b.d.hir["operation"])):
        return
    if store["op"] == "Ref":
        source = issued(b, w)
    else:
        edit = written(b, w)
        if not edit or edit[-1] != "assign" or not resolved_use(b, l, list(edit[6:8]), True):
            return
        source = using(b, w)
        if source is not None and erased(b.events[source]["type"]) != v["ty"]:
            return
    if source is not None:
        return w, source, *use


def pair(b, first, second, l):
    before, after = version(b, first, l), version(b, second, l)
    if not before or not after or before[0] == after[0]:
        return
    reset = after[0]
    edit = written(b, reset)
    a, z = b.site(first)["span"], b.site(second)["span"]
    if (not edit or edit[-1] != "assign" or edit[:2] != tuple(b.site(reset)["span"])
            or not resolved_use(b, l, list(edit[6:8]), True) or not a[1] <= edit[0] < edit[1] <= z[0]
            or not linear(b, first, reset) or not linear(b, reset, second)):
        return
    cases = outcomes(b, b.events[first]["at"][0])
    if any(outcomes(b, b.events[x]["at"][0]) != cases for x in (reset, second)):
        return
    via = [*before, *after]
    for case in cases:
        check = decision(b, *case[2:4])
        if not check or check[0] != case:
            return
        via.extend(check[1])
    return via


def witnesses(b, ns, l, row):
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != row or m.end != row or m.endpoints != (m.handle, None)
                or not binding(b, m.binding, l) or not (name := column(b, l, m))
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane or m.binding not in b.d.declared[m.handle]
                or (m.binding.start, m.binding.stop) not in b.d.tokens[m.handle]
                or not all(on_site(b, i, m) and tuple(b.site(i)["span"]) in b.d.tokens[m.handle] for i in ns)):
            continue
        label = quote(name + ".")
        start = "This is the last direct use of the "
        first = t.match(start + "reference in " + label, "Last direct use of " + label,
                        context=qualifier(b, ns[0]))
        second = t.match(start + "current reference in " + label,
                         "Last direct use of the current reference in " + label, context=qualifier(b, ns[1]))
        if (agreement(t, first) == agreement(t, second) == ""
                and first[1][0] < second[1][0] and first[2][0] < second[2][0]
                and all(sum("last direct use" in w.lower() for _, w in seq) == 2 for seq in t.words)):
            yield [first, second]


def run(b):
    groups = defaultdict(list)
    for n in b.kind["ReferenceLastUse"]:
        p = b.events[n]["place"]
        if not p["projection"]:
            groups[p["local"], written_row(b, n)].append(n)
    for (l, row), ns in groups.items():
        v = b.v[l]
        if (len(ns) != 2 or not v["ref"] or v["arg"] or not v["user"] or v["guard_ref"]
                or not b.root(l) or not (via := pair(b, *ns, l))):
            continue
        hits = only(witnesses(b, ns, l, row))
        # Existing independent readings can both select the first sentence.
        # Joint proof must stand even after those conflicting readings vanish.
        if hits and all(b.conclusions[h][1] == [hits[0]] for n in ns for h in b.reasons[n]):
            b.record(ns, hits, "last uses before and after reassigning a reference", via=via)
