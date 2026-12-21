"""Shared autoref of a field used as the base of a returned subscript.

Check the receiver sentence independently of the transfer to the
caller. The field dot and the call must both state the input on the
borrow row. The return arrow and the reborrow chain identify the use.
"""
from rv3_borrows import erased
from rv3_boundaries import edges
from rv3_contact import access_name
from rv3_inventory import region_points
from rv3_link_indexed_returns import captions, chain, subscript
from rv3_link_o_projections import binding
from rv3_observe import LEND, only
from rv3_paths import outcomes, written_row


def consistent(b, p, name):
    """The field name in the rustc place must agree with its index.

    A reference parameter can lack its own member table. Check the
    same type's direct member entries and the field names in other
    projections of that reference type for a conflicting slot.
    """
    index = p["projection"][1]["field"]
    ty = b.v[p["local"]]["ty"]
    for key, table in b.d.members.items():
        if b.d.bodies[key.body]["vars"][key.local]["ty"] != ty[1:]:
            continue
        for path, field in table.items():
            if len(path) == 1 and (path[0] == index) != (field == name):
                return False
    for raw in b.d.bodies.values():
        for e in raw["events"]:
            place = e["place"]
            steps = place["projection"]
            if (raw["vars"][place["local"]]["ty"] == ty and len(steps) >= 2 and steps[0] == "deref"
                    and isinstance(steps[1], dict) and "field" in steps[1] and e.get("fields")
                    and e["fields"][0] and (steps[1]["field"] == index) != (e["fields"][0] == name)):
                return False
    return True


def field_input(b, q, steps):
    i, w, move = q.inputs()
    borrow, store, sent, result = (b.events[k] for k in (i, w, move, q.result))
    bb = b.blocks[result["at"][0]]
    p = borrow["place"]
    l = p["local"]
    if (borrow["k"] != "Borrow" or borrow["kind"] != "Shared" or borrow["loan"] is not None
            or len(borrow["fields"]) != 1 or only(b.peers(borrow["at"], LEND)) != i
            or store["op"] != "Ref" or store["place"] != borrow["store"] or store["successor"] is not None
            or store["fields"] or store["unsize_slice"] or store["repr"]["glue"]
            or sent["place"] != store["place"] or sent["repr"] != store["repr"]
            or not b.scratch(borrow["store"]["local"]) or not b.v[borrow["store"]["local"]]["immutable_ref"]
            or b.v[borrow["store"]["local"]]["ty"] != erased(store["type"])
            or not bb["checked"] or bb["end"] != result["at"] or bb["targets"] != bb["checked_targets"]
            or edges(b, result["at"]) != [tuple(result["successor"])] or outcomes(b, result["at"][0])):
        return
    points = set(region_points(b.raw["inferred"].get(str(borrow["region"]), "")))
    if (any(tuple(b.events[k]["at"]) not in points for k in (i, move, *steps))
            or tuple(result["successor"]) not in points
            or any(written_row(b, k) != q.op[2] for k in (*q.inputs(), q.result, *steps))):
        return
    hits = only(refs for t in b.participants[l] if t.m.line == q.op[2] and (refs := captions(b, q, steps, t)))
    if not hits:
        return
    dot, cue, arrow = [b.by_target[h[0]].m for h in hits]
    if (not binding(b, dot.binding, l) or not consistent(b, p, borrow["fields"][0])
            or any(not m.hit or b.d.stroke_lanes.get(m.id) or not b.d.on_branch(m) for m in (dot, cue, arrow))
            or dot.endpoints != cue.endpoints or dot.endpoints != arrow.endpoints
            or not dot.column or not dot.binding or dot.binding != cue.binding
            or (subject := access_name(b, i, dot)) is None or access_name(b, i, cue) != subject
            or subject != ("*" if len(p["projection"]) == 3 else "") + dot.column):
        return
    return hits


def run(b):
    for n in b.kind["CallResult"]:
        q = subscript(b, n)
        if (not q or q.mutable or b.rows[q.loan]["rule"] or b.reasons[q.loan]
                or not b.events[q.loan]["fields"] or not (steps := chain(b, q))):
            continue
        hits = field_input(b, q, steps)
        if hits:
            b.record([q.loan], hits, "shared field borrow for the returned subscript",
                     via=[q.stage, q.moved, q.result, *steps])
