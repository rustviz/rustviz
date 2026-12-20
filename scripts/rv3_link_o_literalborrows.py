"""One literal on the row of the match scrutinee.

The same glyph can identify the as_str call without also identifying
a later comparison. Require the actual reborrow and the literal there.
"""
from bisect import bisect_right

from rv3_borrows import issued
from rv3_boundaries import edges
from rv3_contact import on_site
from rv3_link_branch_ends import decision
from rv3_link_deref import includes
from rv3_link_issuance import reference
from rv3_link_literal_comparisons import comparison, proofs
from rv3_link_reused_fields import read
from rv3_observe import only
from rv3_paths import check_path, outcomes, written_row


def checked(b, k):
    u = b.blocks[k]
    return u["checked"] and u["real"] and not u["cleanup"] and u["targets"] == u["checked_targets"]


def guard(b, recv, head, path):
    """If both tests select Some, follow the actual field to the guard view."""
    if not head and not path:
        return []
    if head != "When both tests match Some, " or len(path) != 2:
        return
    via = []
    pair = None
    for field, (test, variant, k, dest, tag) in enumerate(path):
        step = decision(b, k, dest)
        if ((test, variant) != ("variant", "Some") or not checked(b, k) or not step
                or step[0] != path[field] or step[1][1] != tag):
            return
        via.extend(step[1])
        inp = b.events[tag]["input"]
        if field == 0:
            pair = inp["local"]
        if inp != dict(local=pair, projection=[{"field": field}]):
            return
    if (path[0][3] != path[1][2] or b.v[pair]["ty"] !=
            "(std::option::Option<std::string::String>, std::option::Option<std::string::String>)"):
        return
    r = b.events[recv]
    view = only(b.defs[r["place"]["local"]])
    if view is None or (n := issued(b, view)) is None:
        return
    q = b.events[n]
    if (q["kind"] == "Shared" and q["fields"] == ["1", "0"]
            and q["place"] == dict(local=pair, projection=[{"field": 1}, {"downcast": 1}, {"field": 0}])
            and r["place"] == dict(local=q["store"]["local"], projection=["deref"])
            and b.reaches(view, recv) and includes(b, n, recv)):
        return [*via, n, view]


def literal(b, result, n, t):
    hit = comparison(b, result, n)
    if not hit:
        return
    store, arg, eq, switch, yes = hit
    q = b.events[n]
    m = t.m
    p = b.events[result]
    e = b.events[eq]
    start, stop = b.site(n)["span"]
    if (m.column or m.binding or b.d.stroke_lanes.get(m.id) or not on_site(b, n, m)
            or bisect_right(b.d.offs, start) != m.line or bisect_right(b.d.offs, stop - 1) != m.line
            or not all(written_row(b, j) == m.line for j in (result, n, store, arg, eq))
            or q["loan"] is not None or reference(b, n) != store or b.events[store]["auto_ref"]
            or not includes(b, n, n) or not includes(b, n, eq)
            or p["successor"] != [q["at"][0], 0] or e["at"] != [q["at"][0], q["at"][1]+1]
            or any(not checked(b, ev["at"][0]) or edges(b, ev["at"]) != [tuple(ev["successor"])]
                   for ev in (p, e))):
        return
    k = b.events[switch]["at"][0]
    u = b.blocks[k]
    if not checked(b, k) or not u.get("switch") or len(u["switch"]) != 1:
        return
    value, no = u["switch"][0]
    if (value != "0" or no == yes or decision(b, k, yes) != (("bool", True, k, yes, None), [switch, eq])
            or decision(b, k, no) != (("bool", False, k, no, None), [switch, eq])):
        return
    label = t.words[0][0][0]
    article = "the" if label else "The"
    text = b.source(n)
    if read(t, label, [f"{article} comparison with {text}, if reached, reborrows as_str’s result."],
            [f"{article} test against {text} reborrows as_str’s result."]) and check_path(b, n, m, label):
        return label


def run(b):
    for ids, hits, via, uses in proofs(b):
        n = only(uses)
        if n is None or len(ids) != 2 or b.reasons[n] or b.rows[n]["rule"]:
            continue
        t = b.by_target[hits[0][0]]
        head = literal(b, ids[0], n, t)
        path = outcomes(b, b.events[n]["at"][0])
        if head is None or path != outcomes(b, b.events[ids[0]]["at"][0]):
            continue
        extra = guard(b, via[0], head, path)
        if extra is not None:
            support = [j for j in [*ids, *via, *extra] if j != n]
            b.record([n], hits, "same-row string literal reborrows the scrutinee",
                     via=list(dict.fromkeys(support)), unbound="fn")
