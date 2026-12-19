"""Drops and the adjacent end of storage on distinct exits from a loop."""
from rv3_contact import column
from rv3_departures import routes
from rv3_destruction import verify_retained
from rv3_inventory import unoccupied
from rv3_link_exits import endpoint
from rv3_link_jumps import decisions, identified, route
from rv3_observe import only, quote
from rv3_paths import check_path, written_row


def all_moved(b, i, graph):
    """The compiler retains no destructor. Every field has a distinct move."""
    e = b.events[i]
    l = e["place"]["local"]
    count = b.v[l].get("product_fields")
    if (not count or e["drop_origins"] or not unoccupied(b.raw, e, b.events, b.defs)
            or next(b.peers(e["at"], "RuntimeDrop"), None) is not None
            or any(not bb["cleanup"] and bb["at"] == e["at"]
                   and bb["op"] in ("box", "call", "drop") for bb in graph.values())):
        return
    moves = []
    for pos in range(count):
        field = dict(local=l, projection=[dict(field=pos)])
        if field not in e["absent"] or field in e["initialized"]:
            return
        j = only(j for j in b.users[l] if b.events[j]["k"] == "Move"
                 and b.events[j]["place"] == field)
        if j is None or b.events[j]["copy_type"] or not b.events[j]["move_out"]:
            return
        moves.append(j)
    # No intervening reset of the root or a component, even on a
    # different predecessor. Check the last move first.
    after = i
    chain = []
    while moves:
        before = only(j for j in moves if b.reaches(j, after))
        if before is None:
            return
        moves.remove(before)
        chain.append(before)
        after = before
    return chain[::-1]


def conditional(b, i, graph):
    e = b.events[i]
    r = only(b.peers(e["at"], "RuntimeDrop"))
    if r is None or b.rows[r]["rule"] or e["place"] not in e["initialized"] or e["place"] not in e["absent"]:
        return
    run = b.events[r]
    if (not run["guard"] or run["variant_gate"] or run["place"] != e["place"]
            or run["type"] != b.v[e["place"]["local"]]["ty"]
            or verify_retained(b, e, run, graph) != e["place"]):
        return
    if [k for k, bb in graph.items() if not bb["cleanup"] and bb["at"] == e["at"]
            and bb["op"] in ("box", "call", "drop")] == [run["runtime"][0]]:
        return r


def captions(b, n, row, anchor, siblings, moved):
    l = b.events[n]["place"]["local"]

    def distinct(m, seq, k, width):
        cue = seq[k][0]
        return (cue.startswith(("On each pass where ", "In the if ", "When "))
                and not any(p for p, _ in seq[k+1:k+width]) and check_path(b, n, m, cue)
                and not any(check_path(b, other, m, cue) for other in siblings if other != n))

    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != row or m.end != row or m.endpoints != (m.handle, None)
                or not routes(b.d, b.raw).lane(m, anchor) or not identified(b, l, m)
                or not (name := column(b, l, m))):
            continue
        s = quote(name)
        if moved:
            left = ["all fields moved[.]", "Neither " + s + " nor any of its fields can be used as a value[.]",
                    s + " goes out of scope[.]", "Nothing is left to drop[.]"]
            right = ["all fields moved out of " + s + "[.]", "No value left to read[.]",
                     s + " leaves scope[.]", "Nothing dropped[.]"]
        else:
            left = ["Rust checks a drop flag and drops " + s + " only if (?:it still holds a value|initialized)[.]",
                    "The scope for " + s + " ends here[.]"]
            right = [s + " dropped if initialized[.]", "End of scope for " + s + "[.]"]
        hit = t.match(left, right, context=distinct)
        if hit and t.words[0][hit[1][0]][0] == t.words[1][hit[2][0]][0]:
            yield hit


def jump_drops(b, candidates):
    graph = {bb["bb"]: bb for bb in b.raw["runtime_graph"]}
    for i in b.kind["DropSite"]:
        e = b.events[i]
        l = e["place"]["local"]
        if (b.rows[i]["rule"] or e["replace"] or not e["tracked"] or not e["drop_live"]
                or not e["glue"] or not e["normal"] or e["place"]["projection"] or b.site(i)["macros"]):
            continue
        siblings = [j for j in b.users[l] if b.events[j]["k"] == "ScopeEnd"]
        n = only(j for j in siblings if b.events[j]["at"] == e["normal"])
        if (n is None or not endpoint(b, n) or b.site(i)["span"] != b.site(n)["span"]
                or b.pred.get(tuple(e["normal"])) != {tuple(e["at"])}
                or b.reasons[n] and b.reasons[i]):
            continue
        choices = list(route(b, n, candidates))
        via = []
        anchor = None
        row = written_row(b, n)
        if choices:
            if len(choices) != 1:
                continue
            jp, _, witness = choices[0]
            if not decisions(b, n, jp) or any(j != jp and j[2] == jp[2] for j in candidates):
                continue
            anchor, row = jp[:2], jp[2]
            via.append(witness)
        elif not any(next(route(b, j, candidates), None) for j in siblings if j != n):
            continue
        r = conditional(b, i, graph)
        moved = all_moved(b, i, graph) if r is None and choices else None
        if r is None and not moved:
            continue
        hit = only(captions(b, n, row, anchor, siblings, moved))
        if not hit:
            continue
        rows = {row: "loop departure ending storage"} if choices else {}
        if moved:
            if not b.reasons[i]:
                b.record([i], [hit], "nothing to drop at jump after every field moved",
                         via=[n, *via, *moved], rows=rows)
        else:
            if not b.reasons[i] and not b.reasons[r]:
                b.record([i, r], [hit], "flag-guarded drop at loop exit", via=[n, *via], rows=rows)
            if not b.reasons[n]:
                b.record([n], [hit], "storage ends after conditional drop at loop exit",
                         via=[i, r, *via], rows=rows)
