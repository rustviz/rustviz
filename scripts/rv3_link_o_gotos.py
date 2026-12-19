"""A loan that ends on the only edge out of a goto.

rv3_lending accepts "ends here" when the NLL end is the edge to the next
statement of the same block. A Goto terminator (entering a match arm,
the block after an if, a loop header) has exactly one successor, so its
edge is just as exact. Everything else is rv3_lending's own reading:

* the end is an exact NLL edge of its indexed loan (edge_matches), on a
  real, non-cleanup block whose only normal successor is the end's;
* the lender is named and the issue is a Ref assignment (issue_store);
* the holder suffix is " created for H" when the reference was assigned
  straight to a named local H, or none when this is the lender's only
  end on that edge;
* the sentence is on the lender's own dot on the end's row, with its
  path prefix checked by check_path:
  "<prefix>The <kind> borrow of <src><suffix> ends here." /
  "<prefix>The <kind> borrow of <src><suffix> ends."
"""
from rv3_borrows import edge_matches, issue_store, loan_key
from rv3_boundaries import edges
from rv3_contact import access_name, anchors, on_site, qualifier
from rv3_observe import quote


def run(b):
    for n in b.kind["LoanEnd"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        end = b.events[n]
        if end["loan"] is None or end.get("imaginary"):
            continue
        block, index = end["at"]
        if end["successor"] == [block, index + 1]:
            continue
        here = b.blocks[block]
        nxt = b.blocks[end["successor"][0]]
        if (not here["real"] or here["cleanup"] or here.get("switch") or not nxt["real"] or nxt["cleanup"]
                or list(end["at"]) != list(here["end"]) or edges(b, end["at"]) != [tuple(end["successor"])]
                or end["successor"][1] != 0 or here.get("callee")):
            continue
        issues = [i for i in b.kind["Borrow"] + b.kind["Reservation"] if loan_key(b.events[i]) == loan_key(end)]
        if len(issues) != 1:
            continue
        i = issues[0]
        q = b.events[i]
        l = q["place"]["local"]
        if b.rows[i]["rule"] or not b.root(l) or issue_store(b, i) is None or not edge_matches(b, i, n):
            continue
        related = []
        dest = q["store"]["local"]
        if not q["store"]["projection"] and b.root(dest):
            related.extend(" created for " + label for label in sorted({name for _, name in anchors(b, dest)}))
        if not any(m != n and b.events[m]["at"] == end["at"] and b.events[m]["place"] == q["place"]
                   and b.events[m]["successor"] == end["successor"] for m in b.kind["LoanEnd"]):
            related.append("")
        kind = "immutable" if q["kind"] == "Shared" else "mutable"
        done = False
        for t in b.participants[l]:
            if t.m.role != "dot" or not on_site(b, n, t.m):
                continue
            # Stripping the lane must not turn an arm entry into a
            # plain goto on the same line. At a join the incoming
            # stroke alone need not describe the event.
            stroke = b.d.stroke_lanes.get(t.m.id)
            if stroke and stroke != t.m.lane:
                leg = b.d.legs.get((b.owner, stroke.split("/")[-1]))
                x, y = b.site(n)["span"]
                if leg and leg[2] == t.m.line and leg[8] <= x < y <= leg[9]:
                    continue
            src = access_name(b, i, t.m)
            if not src:
                continue
            for suffix in related:
                stem = "[Tt]he " + kind + " borrow of " + quote(src + suffix + " ends")
                hit = t.match(stem + r" here\.", stem + r"\.", context=qualifier(b, n))
                if hit:
                    b.record([n], [hit], "loan ends on the only edge of a goto", via=[i])
                    done = True
                    break
            if done:
                break
