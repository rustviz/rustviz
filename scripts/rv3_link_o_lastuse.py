"""'This is the last direct use of X' on a reference's own mark.

ReferenceLastUse is rustc's entry-to-exit liveness transition at
an actual access. A dead branch, replacement or different earlier
content of the same slot cannot supply that access. This says nothing
about the caller's original value, the region, or the lender.
"""
from rv3_borrows import issue_store
from rv3_boundaries import related_input
from rv3_contact import anchors, on_site, qualifier
from rv3_link_branch_ends import unique
from rv3_observe import LEND, only, quote
from rv3_paths import written_row


def operand(b, i):
    """Corroborate the direct access at this instruction."""
    inputs = related_input(b, i)
    n = only(k for k in inputs if b.events[k]["k"] in LEND | {"Copy", "ReferentWrite"})
    if n is None:
        return
    op = b.events[n]
    place = op["place"]
    path = place["projection"]
    if path and path[0] != "deref":
        return
    if op["k"] in LEND:
        a = issue_store(b, n)
        if a is not None:
            return [n, a]
    elif op["k"] == "Copy":
        if op["copy_type"] and op["op"] == "Use":
            return [n]
    elif path and not b.v[place["local"]]["immutable_ref"]:
        a = only(b.peers(op["at"], "Assignment", place))
        if a is not None and b.events[a]["successor"] == op["successor"]:
            return [n, a]


def run(b):
    for i in b.kind["ReferenceLastUse"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        e = b.events[i]
        l = e["place"]["local"]
        if not b.v[l]["ref"] or e["place"]["projection"] or e["also_defines"]:
            continue
        inputs = operand(b, i)
        if not inputs or any(j != i and b.events[j]["place"] == e["place"]
                             and written_row(b, j) == written_row(b, i)
                             for j in b.kind["ReferenceLastUse"]):
            continue
        for t, label in anchors(b, l, ("dot", "call")):
            m = t.m
            if m.end != m.line or m.endpoints != (m.handle, None) or not on_site(b, i, m):
                continue
            name = quote(label)
            hit = t.match("[Tt]his is the last direct use of " + name + r"\.",
                          "[Ll]ast direct use of " + name + r"\.", context=qualifier(b, i))
            if hit and unique(t, hit):
                b.record([i], [hit], "last direct use of the reference variable", via=inputs)
                break
