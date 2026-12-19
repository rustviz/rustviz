"""Method loans on a closure field, including an inner call on the receiver.

The constructor fixes which field the receiver denotes. Check its issue
and return in the closure, even when only one of those is still open.
"""
from rv3_captures import inside
from rv3_link_call_ends import continuous
from rv3_link_capture_methods import construction, proof, resolve
from rv3_link_issuance import reference
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_observe import LEND, only, quote
from rv3_paths import outcomes, written_row


def loan(b, i, built):
    q = b.events[i]
    if q["place"]["local"] != 1 or reference(b, i) is None:
        return
    info = resolve(b, i, built)
    if not info:
        return
    f, _, c, ids, _ = info
    a, key = f.parent, f.binding
    end = only(n for n in ids if b.events[n]["k"] == "LoanEnd")
    x, z = b.site(i)["span"]
    ctor = a.site(f.creation)
    if (end is None or not binding(a, key, key.local) or contrary(a, f.creation)
            or ctor["span"] != ctor["callsite"] or b.raw["source"]["macros"]
            or only(h[:2] for h in b.d.hir["closure"] if h[0] < x < z <= h[1]) != tuple(ctor["span"])
            or c.site["macros"] or c.site["span"] != c.site["callsite"]
            or not continuous(b, i, end) or b.events[end]["successor"] != b.events[c.result]["successor"]):
        return
    for k in {q["at"][0], b.events[end]["at"][0]}:
        if not b.blocks[k]["real"] or b.blocks[k]["cleanup"] or outcomes(b, k):
            return
    return info


def nested(b, i, info, built):
    """A generic start and a named return surround the other receiver's pair.

    Resolve both calls. The earlier Ref must remain live through the
    inner invocation, which is inside an argument of the outer method.
    """
    f, member, c, ids, behind = info
    if member or behind or f.through or b.events[i]["kind"] != "Shared":
        return
    row = written_row(b, i)
    q = b.events[i]
    j = only(k for k in b.users[1] if k != i and b.events[k]["k"] in LEND
             and b.events[k]["place"] == q["place"] and written_row(b, k) == row)
    if j is None or b.events[j]["kind"] != "Shared" or not (inner := loan(b, j, built)):
        return
    other, _, child, steps, _ = inner
    r = b.events[j]
    arg = c.argument(1)
    hit = only(proof(b, j, *inner))
    if (not hit or f.operand != other.operand or c.function == child.function
            or not arg or not arg[0] <= child.written[0] < child.written[1] <= arg[1]
            or q["at"][0] != r["at"][0] or q["at"][1] >= r["at"][1]
            or child.block["end"][0] != r["at"][0] or c.block["end"][0] == r["at"][0]):
        return
    t = b.by_target[hit[0]]
    if (tuple(b.site(i)["span"]) not in b.d.tokens.get(t.m.handle, set())
            or any(written_row(b, n) != t.m.line for n in ids)):
        return
    actor = "the captured " + f.binding.name
    stem = "the immutable borrow of " + actor
    start = t.match(quote(stem + " starts here."), quote(actor + " borrowed (immutable)."), context=inside)
    end = t.match(quote(stem + " ends when " + c.function + " returns."),
                  quote(stem + " ends on return from " + c.function + "."), context=inside)
    if (start and end and all(a[0] + 1 == m[0] and sum(m) == z[0]
                              for a, m, z in zip(start[1:], hit[1:], end[1:]))):
        return [start, hit, end], [*steps, child.result]


def run(b):
    if b.raw["kind"] != "Closure" or b.raw["source"]["macros"] or not (built := construction(b)):
        return
    for i in b.kind["Borrow"] + b.kind["Reservation"]:
        if not (info := loan(b, i, built)):
            continue
        f, member, c, ids, _ = info
        keys = [n for n in ids if b.events[n]["k"] in ("Borrow", "LoanEnd")
                and not b.rows[n]["rule"] and not b.reasons[n]]
        if not keys:
            continue
        via = [c.result, *(n for n in ids if n not in keys)]
        if hit := only(proof(b, i, *info)):
            hits = [hit]
            why = ("activated method on a captured receiver ends" if b.events[i]["k"] == "Reservation"
                   else "method loan on a captured field" if member else "method loan on a captured variable")
        elif pair := nested(b, i, info, built):
            hits, extra = pair
            via.extend(extra)
            why = "captured receiver around a nested method"
        else:
            continue
        t = b.by_target[hits[0][0]]
        if (f.binding in b.d.declared[t.m.handle]
                and all(agreement(t, h) == "Inside the closure, " for h in hits)):
            b.record(keys, hits, why, via=via, capture=f.binding)
