"""The destructor of the old occupant at the end of a multiline RHS.

MIR can locate both Drop and the following assignment at the LHS.
Prove the RHS boundary separately, including the hidden initializer
and two relays of a destructuring assignment. Read only the old drop.
"""
from bisect import bisect_right

from rv3_borrows import erased
from rv3_contact import column, lane, qualifier, resolved_use
from rv3_destruction import verify_retained
from rv3_link_branch_ends import decision, unique
from rv3_link_destructure import alternatives, landing
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_overwrites import attached, same_place
from rv3_paths import outcomes, written_row
from rv3_replacements import plain_drop
from rv3_transfers import noncopy, using
from rv3_writes import written


def retained(b, i):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    if (p["projection"] or not e["replace"] or not e["tracked"] or not e["glue"] or not e["drop_live"]
            or p not in e["initialized"] or p in e["absent"] or not b.root(l) or not b.v[l]["needs_drop"]
            or e["glue_paths"] != [p] or not e["normal"] or contrary(b, i)):
        return
    bb = b.blocks[e["at"][0]]
    if (not bb["real"] or bb["cleanup"] or not b.blocks[e["normal"][0]]["real"]
            or [z for z in bb["targets"] if not b.blocks[z[0]]["cleanup"]] != [e["normal"]]):
        return
    n = only(b.peers(e["at"], "RuntimeDrop"))
    if n is None or b.reasons[n] or b.rows[n]["rule"] or b.events[n]["pointer"] or plain_drop(b, i) != n:
        return
    r = b.events[n]
    graph = {x["bb"]: x for x in b.raw["runtime_graph"]}
    live = [j for j, x in graph.items() if x["at"] == e["at"] and not x["cleanup"]]
    if (r["place"] != p or r["fields"] or r["saved"] or r["pointer"] or r["type"] != b.v[l]["ty"]
            or live != [r["runtime"][0]] or verify_retained(b, e, r, graph) != p):
        return
    step = graph[live[0]]
    if (step["flag"] or step["dispatch"] or step["box"]
            or any(z not in graph for z in step["targets"])
            or len([z for z in step["targets"] if not graph[z]["cleanup"]]) != 1):
        return
    return n


def closing(b, i, a, edit):
    """Check every definition of the private slot feeding the store."""
    w = b.events[a]
    p = w["place"]
    l = p["local"]
    site = b.site(i)
    left = list(edit[6:8])
    right = list(edit[10:12])
    if (edit[-1] != "assign" or w["op"] != "Use" or w["successor"] or not w["repr"]["glue"]
            or w["fields"] or erased(w["type"]) != b.v[l]["ty"]
            or site != b.site(a) or site["macros"] or site["lowering"]
            or not left == site["span"] == site["callsite"] or not resolved_use(b, l, left, True)
            or not edit[8] == edit[9] == written_row(b, i)):
        return
    u = using(b, a)
    if u is None:
        return
    new = b.events[u]
    slot = new["place"]
    s = slot["local"]
    defs = b.defs[s]
    if (not noncopy(new) or slot["projection"] or not b.scratch(s) or b.site(u) != site
            or not new["repr"]["glue"] or erased(new["type"]) != b.v[s]["ty"]
            or b.v[s]["ty"] != b.v[l]["ty"] or b.v[s]["source"]["callsite"] != right
            or not alternatives(b, s, u, defs)):
        return
    for j in defs:
        x, y = b.site(j)["callsite"]
        if (b.events[j]["place"] != slot or b.events[j]["type"] != new["type"]
                or not right[0] <= x < y <= right[1]):
            return
    if left != right:
        if not (edit[0] == left[0] < left[1] < right[0] < right[1] == edit[1] and edit[3] == edit[13]):
            return
        which, stop, row, via = "assignment", edit[1], edit[3], [a, u, *defs]
    else:
        middle = only(defs)
        transfer = using(b, middle) if middle is not None and b.events[middle]["k"] == "Assignment" else None
        hidden = only(b.defs[b.events[transfer]["place"]["local"]]) if transfer is not None else None
        goal = landing(b, hidden) if hidden is not None else None
        if not goal or goal.final != a or goal.steps[-4:] != (transfer, middle, u, a):
            return
        init = goal.initializer
        if not (init[10] <= left[0] < left[1] <= init[11] and init[1] == init[7] and init[3] == init[9]):
            return
        which, stop, row, via = "destructuring assignment", init[1], init[3], list(goal.steps)
    if (written_row(b, i) >= row or bisect_right(b.d.offs, stop - 1) != row
            or b.events[i]["normal"] != w["at"]):
        return
    return which, row, via


def receipt(b, i, a, form, row):
    p = b.events[i]["place"]
    l = p["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end or m.line != row
                or not binding(b, m.binding, l) or not (label := column(b, l, m))
                or not lane(b, i, m) or not lane(b, a, m)
                or m.lane and b.d.stroke_lanes.get(m.id) != m.lane
                or form == "assignment" and attached(b, i, m) != label):
            continue
        hit = t.match(quote("Rust drops the old value in " + label + " before replacing it."),
                      "[Oo]" + quote("ld value in " + label + " dropped."), context=qualifier(b, i))
        head = agreement(t, hit)
        if head is None or not unique(t, hit) or hit[1] != [0, 1] or hit[2] != [0, 1]:
            continue
        cases = outcomes(b, b.events[i]["at"][0])
        if head:
            if (len(cases) != 1 or cases[0][0] != "bool" or not head.startswith("When ")
                    or not (test := decision(b, *cases[0][2:4])) or test[0] != cases[0]):
                continue
            yield hit, test[1]
        elif not cases:
            yield hit, []


def run(b):
    slots = {}
    for i in b.kind["DropSite"]:
        if not b.events[i]["replace"] or b.events[i]["place"]["projection"]:
            continue
        a = same_place(b, i)
        if a is None or not (edit := written(b, a)) or not (data := closing(b, i, a, edit)):
            continue
        form, row, via = data
        key = b.events[i]["place"]["local"], row
        slots.setdefault(key, []).append((i, a, form, via))
    for (l, row), matches in slots.items():
        if len(matches) != 1:
            continue
        (i, a, form, via), = matches
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        n = retained(b, i)
        if n is None:
            continue
        match = only(receipt(b, i, a, form, row))
        if match:
            hit, steps = match
            b.record([i, n], [hit], "old value before multiline " + form,
                     via=[*via, *steps], rows={row: "HIR right side ends at this store"})
