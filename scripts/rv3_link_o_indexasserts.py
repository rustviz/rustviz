"""Shared Ref of an Index result feeding one copied assert_eq! operand.

Follow the result through the exact tuple position and Eq. A comparison
which itself borrows the operands needs separate evidence for that loan.
"""
from html import unescape

from rv3_borrows import edge_matches, erased
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import on_site
from rv3_inventory import failure_edge, region_points
from rv3_link_call_ends import continuous
from rv3_link_index import subscript
from rv3_link_index_comparisons import operand, receiver
from rv3_link_issuance import reference
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_subscripts import combined, typed
from rv3_link_reused_fields import read
from rv3_observe import only


def comparison(b, q, via, side):
    n, pack, left, right, test = via
    e = b.events[n]
    a = reference(b, n)
    result = b.events[q.result]
    r = result["place"]["local"]
    k, offset = e["at"]
    bb = b.blocks[k]
    check = b.events[test]
    src = call(b, q.result)
    if (a is None or e["fields"] or e["loan"] is not None or e["place"] != dict(local=r, projection=["deref"])
            or contrary(b, n) or not b.v[r]["immutable_ref"] or b.site(n) != b.site(a)
            or erased(b.events[a]["type"]) != b.v[r]["ty"] or b.events[a]["auto_ref"]
            or b.events[a]["unsize_slice"] or b.events[a]["constant"] or b.events[a]["input"]
            or not src.block["checked"] or src.block["targets"] != src.block["checked_targets"]
            or result["successor"] != [k, 0] or edges(b, result["at"]) != [(k, 0)]
            or b.pred.get((k, 0)) != {tuple(result["at"])}):
        return
    field = only(v for v in b.raw["projected_refs"] if v["at"] == e["at"])
    if (not field or field["deref"] != [[0, "shared"]]
            or any(e[h] != field[h] for h in ("store", "place", "region"))):
        return
    if (not bb["checked"] or bb["targets"] != bb["checked_targets"] or bb["cleanup"] or not bb["real"]
            or not bb.get("switch") or len(bb["switch"]) != 1 or len(bb["targets"]) != 2
            or bb["switch"][0][0] != "0" or not failure_edge(b, k, bb["switch"][0][1])
            or check["op"] != "Operator" or check["operator"] != "Eq" or check["place"] != bb["tested"]
            or check["at"] != [k, bb["end"][1] - 1]
            or not offset < b.events[pack]["at"][1] < check["at"][1]):
        return
    arg = left if side == "left" else right
    if b.definition(arg) != a or b.events[arg]["type"] != b.events[a]["type"]:
        return
    points = set(region_points(b.raw["inferred"].get(str(e["region"]), "")))
    if any((k, j) not in points for j in range(offset, bb["end"][1]+1)):
        return
    end = only(i for i in b.kind["LoanEnd"] if edge_matches(b, q.loan, i) and b.rows[i]["lane"] == "normal")
    if (end is not None and continuous(b, q.loan, end) and b.events[end]["at"] == bb["end"]
            and b.events[end]["successor"] == [bb["otherwise"], 0]):
        return [a, end]


def sentence(b, q, pair, side, n):
    t, start = pair
    m = t.m
    name = m.column
    text = f"The {side} side of assert_eq! "
    full = [f"Rust borrows {name} immutably for {q.text}.", f"The immutable borrow of {name} ends here.",
            text + f"uses an immutable reborrow of {q.text}."]
    brief = [f"Immutable borrow of {name} for {q.text}.", f"The immutable borrow of {name} ends.",
             text + f"reborrows {q.text}."]
    if (not binding(b, m.binding, b.events[q.loan]["place"]["local"]) or not on_site(b, n, m)
            or start[1:] != ([0, 1], [0, 1]) or not combined(b, start) or not read(t, "", full, brief)):
        return
    node = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == m.id)
    if node is not None and all(unescape(node.get("data-tooltip-" + h, "")) == " ".join(seq[1:])
                                for h, seq in (("text", full), ("brief", brief))):
        return t.target, [2, 1], [2, 1]


def run(b):
    for i in b.kind["CallResult"]:
        q = subscript(b, i)
        if not q or q.mutable or not (data := operand(b, q)):
            continue
        side, how, via = data
        n = via[0]
        if (how != "copy" or b.rows[n]["rule"] or b.reasons[n] or not typed(b, q)
                or not (pair := only(receiver(b, q))) or not (support := comparison(b, q, via, side))):
            continue
        if hit := sentence(b, q, pair, side, n):
            b.record([n], [hit], "reborrow of the indexed assertion operand before the scalar comparison",
                     via=[*q.inputs(), i, *support, *via[1:]])
