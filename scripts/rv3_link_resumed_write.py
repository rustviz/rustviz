"""Write through the same pointer after a call reborrow has ended.

The call can change the referent. It receives a loan of *m, never m's
own slot. Prove the two uninterrupted segments of m's definition and
the end of the intervening loan, then read the subsequent write on
both the pointer and the named place that the pointer designates.
"""
from rv3_borrows import edge_matches, erased, issued
from rv3_contact import column
from rv3_inventory import region_points
from rv3_link_active_inputs import duration
from rv3_link_phases import phases
from rv3_link_referents import binding, place, pointee, value
from rv3_link_updates import dot, say
from rv3_observe import only, quote
from rv3_writes import written


def call_between(b, a, first, i, m):
    w = b.events[i]
    slot = w["place"]["local"]
    r = only(j for j in b.users[slot] if b.events[j]["k"] == "Reservation")
    if r is None or b.events[r]["place"] != w["place"] or b.events[r]["fields"]:
        return
    ph = phases(b, r)
    if (not ph or ph.method() or ph.end is None or duration(b, ph) != "until return"
            or not b.reaches(a, r) or not b.reaches(r, i)
            or b.v[b.events[ph.store]["place"]["local"]]["ty"] != b.v[slot]["ty"]):
        return
    call = ph.invoke
    k = w["at"][0]
    block = call.block
    if (b.events[a]["at"][0] != b.events[r]["at"][0] or b.events[r]["at"][0] != block["end"][0]
            or block["end"][0] == k or b.pred.get((k, 0)) != {tuple(block["end"])}
            or not block.get("checked") or block["targets"] != block.get("checked_targets")
            or b.events[call.result]["successor"] != [k, 0] or b.blocks[k]["cleanup"]
            or not b.blocks[k]["real"] or b.blocks[k].get("invalid")
            or not binding(b, slot, b.site(r)["span"], m)):
        return
    # The parent's loan covers both segments. The shorter one has
    # disappeared on entry to the write's block.
    j, lo = b.events[a]["at"]
    hi = block["end"][1]
    stop = w["at"][1]
    outer = region_points(b.raw["indexed"].get(str(b.events[first]["region"]), ""))
    inner = region_points(b.raw["indexed"].get(str(b.events[r]["region"]), ""))
    if (not lo < b.events[r]["at"][1] < hi or not 0 < stop < b.blocks[k]["end"][1]
            or any((j, t) not in outer for t in range(lo, hi+1))
            or any((j, t) not in inner for t in range(b.events[r]["at"][1], hi+1))
            or any((k, t) in inner or (k, t) not in outer for t in range(stop+1))
            or (k, stop+1) in outer):
        return
    return [*ph.cuts(), call.result, ph.end]


def receipts(b, i, a, issue, rhs, op):
    w, origin = b.events[i], b.events[issue]
    slot = w["place"]["local"]
    source = pointee(b, i, op, *rhs)
    p = origin["place"]
    root = p["local"]
    if (not source or p["projection"] or origin["fields"] or not b.root(root)
            or origin["kind"] != "Mut { kind: Default }" or origin["store"] != b.events[a]["place"]
            or not b.v[root]["immutable_ref"] or b.v[slot]["ty"] != "&mut " + b.v[root]["ty"]
            or erased(w["type"]) != b.v[root]["ty"] or erased(b.events[a]["type"]) != b.v[slot]["ty"]
            or b.events[a]["auto_ref"] or b.events[a]["successor"] is not None or b.events[a]["fields"]
            or b.site(a)["macros"] or b.site(a)["span"] != b.site(a)["callsite"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and list(h[:2]) == b.site(a)["span"])):
        return
    last = only(b.peers(w["at"], "ReferenceLastUse", b.events[a]["place"]))
    end = only(j for j in b.peers(w["at"], "LoanEnd", p) if edge_matches(b, issue, j))
    if (last is None or b.events[last]["also_defines"] or end is None
            or b.events[end]["successor"] != [w["at"][0], w["at"][1] + 1]):
        return
    for holder in b.participants[slot]:
        mark = holder.m
        name = mark.column
        if not dot(b, i, mark) or place(b, i, op, mark) != "*" + name:
            continue
        steps = call_between(b, a, issue, i, mark)
        if not steps:
            continue
        put = say(b, i, holder, [
            quote(f"This assignment writes a new immutable reference to *{name}."),
            quote(f"This is the last direct use of the current reference in {name}."),
            quote(f"*{name} receives an immutable reference to {source[0]}.")], [
            quote(f"*{name} is written here."),
            quote(f"Last direct use of the current reference in {name}."),
            quote(f"Store an immutable reference to {source[0]} in *{name}.")])
        if not put or any(len(seq) != 3 or any(cue for cue, _ in seq) for seq in holder.words):
            continue
        for behind in b.participants[root]:
            m = behind.m
            label = column(b, root, m)
            if (not label or not dot(b, i, m) or not binding(b, root, b.site(a)["span"], m)
                    or not all(len(seq) == 2 and not any(cue for cue, _ in seq) for seq in behind.words)):
                continue
            change = say(b, i, behind, [
                quote(f"The mutable borrow of {label} created for {name} ends here."),
                quote(f"Writing through {name} makes {label} point to {source[0]}.")], [
                quote(f"The mutable borrow of {label} created for {name} ends."),
                quote(f"{label} now points to {source[0]}.")])
            if change:
                yield [put, change], [issue, a, *steps, *source[1], i, last, end]


def resumed_write(b):
    for n in b.kind["ReferentWrite"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        q = b.events[n]
        p = q["place"]
        slot = p["local"]
        if (p["projection"] != ["deref"] or not b.root(slot) or b.v[slot]["arg"]
                or b.v[slot]["guard_ref"] or not b.v[slot]["ref"] or b.v[slot]["immutable_ref"] or b.v[slot]["copy_type"]
                or q["successor"] is not None or only(b.peers(q["at"], "ReferentWrite")) != n):
            continue
        i = only(b.peers(q["at"], "Assignment", p))
        a = only(j for j in b.defs[slot] if not b.events[j]["place"]["projection"])
        if i is None or a is None or set(b.defs[slot]) != {a, i}:
            continue
        issue = issued(b, a)
        op = written(b, i)
        w = b.events[i]
        if (issue is None or w["op"] != "Use" or w["fields"] or w["unsize_slice"]
                or w["successor"] is not None or b.site(i)["macros"] or b.site(i)["span"] != b.site(i)["callsite"]
                or not op or op[-1] != "assign" or op[2] != op[3]
                or not op[0] == op[6] < op[7] < op[10] < op[11] == op[1]):
            continue
        rhs = value(b, i, op)
        if rhs and (proof := only(receipts(b, i, a, issue, rhs, op))):
            b.record([n], proof[0], "write to the original referent after a call reborrow ends", via=proof[1])
