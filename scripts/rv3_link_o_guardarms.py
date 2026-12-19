"""A guard reference, its successful cut and its cut on resuming a match.

The two dots have the same source line but sit in different arms. Check
the exact ReferenceBranch, the switch and the first normal instruction
on resumption. Require a separate caption for each of the two exits.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_boundaries import edges
from rv3_contact import access_name, column, field_at, qualifier
from rv3_end_origins import both_exits, switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision, heading, unique
from rv3_link_call_ends import continuous
from rv3_link_guards import origin as guard_view, same_edge, selected_lane, start
from rv3_link_o_boxonly import contrary
from rv3_link_o_options import fixed_input
from rv3_link_o_projections import binding
from rv3_link_possible import distinct, origin
from rv3_observe import only, quote
from rv3_paths import fits, outcomes, written_row
from rv3_transfers import tuple_fields


def view_of(b, view):
    v = b.events[view]
    slot = v["place"]
    s = slot["local"]
    guard = b.v[s]
    name = b.root(s)
    i = only(j for j in b.peers(v["at"], "Borrow") if b.events[j]["store"] == slot)
    if (i is None or slot["projection"] or not name or not guard["guard_ref"] or not guard["immutable_ref"]
            or only(b.peers(v["at"], "GuardView", slot)) != view):
        return
    q = b.events[i]
    a = issue_store(b, i)
    p = q["place"]
    l = p["local"]
    x, y = b.site(i)["span"]
    g = only(h for h in b.d.hir["guard"] if h[4] == b.owner and h[7] <= x < y <= h[8])
    if (not g or not b.root(l) or q["loan"] is None or q["kind"] != "Shared"
            or a is None or not b.blocks[q["at"][0]]["real"] or b.blocks[q["at"][0]]["cleanup"]
            or issued(b, a) != i or erased(b.events[a]["type"]) != guard["ty"]
            or b.site(i)["macros"] or b.site(view) != b.site(i) or b.site(a) != b.site(i)
            or not only(h for h in b.d.hir["binding"] if h[:2] == (x, y) and h[4:] == (name, "value"))
            or not only(d for d in guard["names"] if d["place"] == slot and d["name"] == name
                        and d["source"]["span"] == [x, y])):
        return
    path = p["projection"]
    if not path or contrary(b, i):
        return
    proof = guard_view(b, view)
    if proof:
        _, _, _, _, prefix, case, via = proof
        return i, a, g, name, prefix, case, via
    if outcomes(b, q["at"][0]) or not all(isinstance(item, dict) for item in path):
        return
    ty = b.v[l]["ty"]
    if len(path) == 1 and "constant_index" in path[0]:
        pos = path[0]["constant_index"]
        size = pos["min_length"]
        if (not q["fields"] and not pos["from_end"] and 0 <= pos["offset"] < size
                and ty == "[" + guard["ty"][1:] + "; " + str(size) + "]"):
            return i, a, g, name, "array", None, []
        return
    if len(path) < 2 or len(q["fields"]) != len(path):
        return
    for part, field in zip(path, q["fields"], strict=True):
        pair = tuple_fields(ty)
        if not pair or part.get("field") not in (0, 1) or str(part["field"]) != field:
            return
        ty = pair[part["field"]]
    if guard["ty"] == "&" + ty:
        return i, a, g, name, None, None, []


def resume(b, g, n):
    e = b.events[n]
    k, f = e["at"][0], e["successor"][0]
    arm = b.d.legs.get((b.owner, f"{g[5]}.{g[6]}"))
    other = b.d.legs.get((b.owner, f"{g[5]}.{g[6]+1}"))
    rest = b.blocks[f]
    to = only(rest["targets"])
    if (not arm or not other or arm[-1] != "match" or other[-1] != "match"
            or arm[8:10] != g[7:9] or not g[8] <= g[0] < g[1] <= arm[0]
            or arm[4:6] != other[4:6] or arm[1] > other[8]
            or any(h[4:7] == (b.owner, g[5], g[6]+1) for h in b.d.hir["guard"])
            or tuple(b.site(n)["span"]) != g[:2] or b.site(n)["macros"]
            or not rest["real"] or rest["cleanup"] or not to or to[1]
            or edges(b, rest["end"]) != [tuple(to)] or b.pred[f, 0] != {tuple(e["at"])}
            or tuple(b.sites[loc(rest["end"])]["span"]) != g[:2]):
        return
    x, y = b.sites[loc(to)]["span"]
    if not (other[8] <= x < y <= other[9] or other[0] <= x < y <= other[1]):
        return
    no = decision(b, k, f)
    if no and no[0][:2] == ("bool", False) and not fixed_input(b, no[1][0], b.blocks[k]["tested"]):
        return no


def cuts(b, i, g):
    pair = both_exits(b, i, g)
    if not pair or any(b.events[j]["imaginary"] or b.rows[j]["rule"] or not same_edge(b, i, j) or not origin(b, i, j)
                       or not continuous(b, i, j) or contrary(b, j) for j in pair):
        return
    n = only(j for j in pair if switch(b, j))
    if n is None or not (no := resume(b, g, n)):
        return
    ref = only(b.peers(b.events[n]["at"], "ReferenceBranch", b.events[i]["store"]))
    if ref is None or b.events[ref]["imaginary"] or b.events[ref]["successor"] != b.events[n]["successor"]:
        return
    j = next(h for h in pair if h != n)
    other = b.events[j]
    yes = decision(b, no[0][2], other["at"][0])
    if (yes and yes[0][:2] == ("bool", True) and yes[1] == no[1]
            and edges(b, other["at"]) == [tuple(other["successor"])] and not b.site(j)["macros"]):
        return j, n, yes[0], no[0], [*no[1], ref]


def source(b, i, t, g, arm, prefix):
    q = b.events[i]
    l = q["place"]["local"]
    m = t.m
    if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end
            or not m.lane or b.d.stroke_lanes.get(m.id) != m.lane or not selected_lane(b, g, m, arm)
            or not binding(b, m.binding, l) or not (label := column(b, l, m, field=prefix is None))):
        return
    if prefix is None:
        path = tuple(step["field"] for step in q["place"]["projection"])
        if (access_name(b, i, m) != label or len(q["fields"]) != len(path)
                or any(field_at(b.d.members[m.binding], path[:k+1]) != field
                       for k, field in enumerate(q["fields"]))):
            return
        return label
    if prefix == "array":
        return label + "[" + str(q["place"]["projection"][0]["constant_index"]["offset"]) + "]"
    return prefix + label


def ending(b, i, t, n, outcome, src):
    context = qualifier(b, n, distinguish=True) if outcome[1] else heading(b, n)

    def path(m, seq, k, width):
        head = seq[k][0]
        return (head.startswith("When ") and head.endswith(", ") and context(m, seq, k, width)
                and fits(b, head[5:-2].split(" and ")[-1], outcome)
                and distinct(b, i, n, m, head, ""))

    stem = quote("the immutable borrow of " + src + " ends")
    hit = t.match(stem + " here[.]", stem + "[.]", context=path)
    if hit and unique(t, hit):
        return hit


def pair(b, view, data, exits):
    i, a, g, name, prefix, case, extra = data
    j, n, yes, no, steps = exits
    l = b.events[i]["place"]["local"]

    def context(m, seq, k, width):
        head = seq[k][0]
        return (head in ((f"In the {case} arm, ", f"When Rust matches {case}, ") if case else ("",))
                and qualifier(b, i)(m, seq, k, width))

    for t in b.participants[l]:
        src = source(b, i, t, g, g[6], prefix)
        if not src or not all(written_row(b, h) == t.m.line for h in (i, a, view, j)):
            continue
        first = start(t, src, name, True, case, context)
        good = ending(b, i, t, j, yes, src)
        if not first or not unique(t, first) or not good or any(first[k][0] >= good[k][0] for k in (1, 2)):
            continue
        for u in b.participants[l]:
            if (u.m.line != written_row(b, n) or u.m.handle != t.m.handle
                    or source(b, i, u, g, g[6]+1, prefix) != src):
                continue
            fail = ending(b, i, u, n, no, src)
            if fail:
                yield [i, j, n], [first, good, fail], [a, view, *extra, *steps]


def run(b):
    for view in b.kind["GuardView"]:
        data = view_of(b, view)
        if not data:
            continue
        i, _, g, *_ = data
        if not (exits := cuts(b, i, g)) or b.reasons[exits[1]]:
            continue
        result = only(pair(b, view, data, exits))
        if not result:
            continue
        group, hits, via = result
        if any(b.reasons[j] and not any(h in b.conclusions[r][1] for r in b.reasons[j])
               for j, h in zip(group, hits, strict=True)):
            continue
        targets = [j for j in group if not b.reasons[j]]
        b.record(targets, hits, "guard reference on success and resuming match",
                 via=[*via, *[j for j in group if j not in targets]])
