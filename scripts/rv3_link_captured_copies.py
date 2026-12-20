"""A captured Copy value read inside its closure.

The closure can hold either the value or a loan. Resolve its actual
slot from the creation operands. The inner copy must feed the return
place directly or be the single operand staged for a boolean switch.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_closure_moves import attached, fields, source, tested
from rv3_link_captured_outputs import INSIDE, creation
from rv3_link_issuance import reference
from rv3_link_reused_fields import read
from rv3_link_supplied_refs import moved
from rv3_observe import only
from rv3_paths import direct_outcome, outcomes, written_row
from rv3_receipts import inputs
from rv3_transfers import using


def origin(b, slot, n):
    a = slot.outer
    x = b.events[n]
    span = b.site(n)["span"]
    key = slot.binding
    root = only(u for u in b.d.hir["use"] if u[4] == b.owner and u[0] == span[0] and u[1] <= span[1])
    if (not root or root[5:7] != (key.start, key.stop) or root[-1] != key.name
            or b.source(n) != slot.label or not source(b, slot, n)
            or not slot.span[0] <= span[0] < span[1] <= slot.span[1]):
        return
    pos = only(step["field"] for step in x["place"]["projection"] if isinstance(step, dict) and "field" in step)
    op = (inputs(a, slot.build) or {}).get(pos)
    if op is None or a.site(op) != a.site(slot.build) or list(slot.span) != a.site(op)["span"]:
        return
    capture = a.events[op]
    if slot.borrowed:
        d = a.definition(op)
        if d is None or not moved(a, d, op) or a.events[d]["auto_ref"]:
            return
        q = issued(a, d)
        if q is None or reference(a, q) != d:
            return
        loan = a.events[q]
        return (loan["place"]["local"] == key.local and loan["fields"] == slot.label.split(".")[1:]
                and erased(capture["type"]) == ("&" if capture["copy_type"] else "&mut ")+slot.ty)
    return (capture["k"] == "Copy" and capture["copy_type"] and not capture["move_out"]
            and capture["place"]["local"] == key.local and capture["fields"] == slot.label.split(".")[1:]
            and capture["repr"] == x["repr"] and erased(capture["type"]) == slot.ty)


def boolean(b, i, n, slot):
    e = b.events[i]
    bb, step = e["at"]
    branch = b.blocks[bb]
    j = sole(b, i)
    if (slot.ty != "bool" or slot.borrowed or not b.scratch(e["place"]["local"]) or j is None
            or branch.get("tested") != e["place"] or branch["end"] != [bb, step+1]
            or not branch["checked"] or branch["checked_targets"] != branch["targets"]
            or branch.get("invalid") or len(branch["targets"]) != 2):
        return
    sw = b.events[j]
    if (sw["k"] != "Move" or sw["op"] != "SwitchInt" or not sw["move_out"] or not sw["copy_type"]
            or sw["type"] != "bool" or sw["fields"] or sw["ordinal"] or b.rows[j]["rule"] != "C8"
            or b.site(j) != b.site(n) or b.definition(j) != i or tested(b, bb) != slot.label):
        return
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and list(h[11:13]) == b.site(n)["span"]]
    if (len({h[5] for h in legs}) != 1 or sorted(h[-1] for h in legs) not in (["if"], ["else", "if"])
            or any(not slot.span[0] <= h[7] < h[8] <= slot.span[1] for h in legs)):
        return
    return (branch["switch"] == [["0", branch["targets"][0][0]]]
            and branch["otherwise"] == branch["targets"][1][0]
            and all(direct_outcome(b, bb, target) == ("bool", truth, bb, target, None)
                    for (target, _), truth in zip(branch["targets"], [False, True], strict=True)))


def transfer(b, i, n, slot):
    e, x = b.events[i], b.events[n]
    l = e["place"]["local"]
    v = b.v[l]
    if (e["place"]["projection"] or e["fields"] or e["auto_ref"] or e["unsize_slice"] or e["successor"]
            or b.site(i) != b.site(n) or b.site(n)["lowering"] or not x["copy_type"] or x["move_out"]
            or x["fields"] != [None] or x["repr"]["glue"] or e["repr"] != x["repr"]
            or not v["copy_type"] or v["needs_drop"] or v["ty"] != slot.ty or erased(e["type"]) != slot.ty
            or only(b.defs[l]) != i or outcomes(b, e["at"][0])
            or only(j for j in b.kind["Copy"] if b.events[j]["place"] == slot.place
                    and written_row(b, j) == written_row(b, n)) != n):
        return
    if l:
        if boolean(b, i, n, slot):
            return "this copies the captured {}.", "copy from the captured {}."
        return
    what = "copy from the captured {} to the return value."
    if v["ref"]:
        if v["immutable_ref"] and slot.ty.startswith("&") and not slot.ty.startswith("&mut "):
            return what.replace("from ", "from the immutable reference in "), what
    elif e["type"] == x["type"]:
        return what, what


def captured_copies(b):
    if b.raw["kind"] != "Closure":
        return
    for n in b.kind["Copy"]:
        if b.rows[n]["rule"] or b.reasons[n] or b.events[n]["place"]["local"] != 1:
            continue
        i = only(b.peers(b.events[n]["at"], "Assignment"))
        if i is None or using(b, i) != n or b.rows[i]["rule"] or b.reasons[i]:
            continue
        slot = only(s for s in fields(b) if origin(b, s, n))
        if not slot or not (words := transfer(b, i, n, slot)):
            continue
        for t in slot.outer.participants[slot.binding.local]:
            m = t.m
            if (not attached(b, slot, n, m) or not creation(slot, m) or m.lane or m.symbols[1]
                    or ".".join(part.partition("@")[0] for part in m.symbols[0].split(".")) != m.column):
                continue
            long, short = [w.format(slot.display(m)) for w in words]
            if hit := read(t, INSIDE, [long], [short]):
                b.record([i, n], [hit], "closure copies its capture directly for a test or return", capture=slot.binding)
