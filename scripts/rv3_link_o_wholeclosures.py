"""The whole owned closure drops, with a separate visible dot per value.

Demand the complete set in environment order. A mention of one capture
cannot certify the destruction of another, even at the same brace.
"""
from rv3_destruction import single_runtime
from rv3_link_captured import construction
from rv3_link_o_captureremnants import creator, exit_drop, receipt, straight
from rv3_observe import LEND, READS, only


def members(b, built, i, n):
    e, r = b.events[i], b.events[n]
    a, _, ops = built
    slots = list(range(len(ops)))
    if (r["guard"] or r["fields"] or r["type"] != b.v[1]["ty"] or single_runtime(b, i) != n
            or e["absent"] or e["initialized"] != [e["place"]] or not straight(b, e)
            or b.v[1].get("drop_fields") != slots or len(b.v[1]["names"]) != len(ops)):
        return
    for state in e["arrivals"]:
        if not (state["whole"] and state["root"] and state["any"]) or state["absent"] or state["parts"]:
            return
    uses = [j for j in b.users[1] if b.events[j]["k"] in READS | LEND]
    if len(uses) != len(ops) or any(b.events[j]["k"] != "Borrow" for j in uses):
        return
    hits, via, keys = [], [], {}
    for idx in slots:
        p = dict(local=1, projection=[dict(field=idx)])
        k = only(j for j in uses if b.events[j]["place"] == p)
        if k is None or not (entry := only(receipt(b, built, [i, n], k, True))):
            return
        f, hit, group = entry
        if (f.operand != ops[idx] or f.place != p or a.events[f.operand]["place"]["projection"]
                or hit[0] in keys or f.binding in keys.values()):
            return
        keys[hit[0]] = f.binding
        hits.append(hit)
        via.extend(group)
    return hits, keys, via


def run(b):
    if b.raw["kind"] != "Closure" or b.v[1]["ref"] or not b.kind["DropSite"]:
        return
    built = construction(b)
    if not built or len(built[2]) < 2 or not (h := creator(b, built)):
        return
    for i in b.kind["DropSite"]:
        n = exit_drop(b, i, h)
        if n is not None and (result := members(b, built, i, n)):
            hits, keys, via = result
            b.record([i, n], hits, "every owned capture drops with the receiver", capture=keys, via=via)
