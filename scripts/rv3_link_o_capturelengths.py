"""The shared receiver of len in a returned, immediate or Box closure.

Reconstruct the environment using the aggregate DefId even when the
function returns an opaque impl Fn. Check the actual loan and its exit
separately from the facts about the argument of len.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_boundaries import edges
from rv3_link_branch_ends import unique
from rv3_link_call_ends import continuous
from rv3_link_enclosed_lengths import attest, constructor
from rv3_link_issuance import reference
from rv3_link_o_boxonly import contrary
from rv3_link_o_captureloans import invoke
from rv3_link_o_innerloans import inner_ref
from rv3_link_o_projections import binding
from rv3_observe import Body, only
from rv3_paths import outcomes
from rv3_transfers import noncopy


def parent(b, form, built):
    a, ctor, _ = built
    e = a.events[ctor]
    if (e["op"] != "Aggregate" or e["successor"] is not None or contrary(a, ctor)
            or not a.blocks[e["at"][0]]["real"] or a.blocks[e["at"][0]]["cleanup"]
            or b.v[1]["source"] != a.site(ctor)):
        return False
    if form == "tail":
        return only(h for h in b.d.hir["tail"] if list(h[:2]) == a.site(ctor)["span"])
    if form == "box":
        return True
    # The parenthesized expression is also the receiver of Fn::call.
    i = sole(a, ctor, {"Borrow"})
    if i is None or a.definition(i) != ctor:
        return False
    w = reference(a, i)
    if (w is None or a.events[i]["place"] != e["place"] or a.events[i]["kind"] != "Shared"
            or a.site(i) != a.site(ctor) or not (use := invoke(a, i, w))):
        return False
    c, _ = use
    return (c.written[-2] == 0 and c.written[6:8] == tuple(a.site(ctor)["span"])
            and erased(a.events[c.result]["type"]) == b.v[0]["ty"])


def receipt(b, form, f, c, ids, hit):
    a, key = f.parent, f.binding
    i, w, move, end = ids
    q, write, arg, cut = (b.events[j] for j in ids)
    t = b.by_target[hit[0]]
    m = t.m
    if (inner_ref(b, i, f) != w or reference(b, i) != w or not continuous(b, i, end)
            or contrary(b, end) or any(outcomes(b, e["at"][0]) for e in (q, cut))
            or not c.block["checked"] or c.block["cleanup"] or not c.block["real"]
            or c.block["end"] != cut["at"] or edges(b, cut["at"]) != [tuple(cut["successor"])]
            or cut["successor"] != b.events[c.result]["successor"] or cut["successor"] not in c.block["checked_targets"]
            or write["fields"] or arg["fields"] or write["repr"] != arg["repr"]
            or b.site(move) != c.site or not binding(a, key, key.local)
            or f.operand is None or not f.by_ref and not noncopy(a.events[f.operand])
            or f.through != (form == "box") or q["fields"] != [None]
            or not unique(t, hit) or any(length != 2 for _, length in hit[1:])
            or key not in b.d.declared[m.handle] or m.lane != b.d.stroke_lanes.get(m.id, "")):
        return False
    if f.ty == "std::string::String":
        return c.block["callee"] == f.ty + "::len"
    return f.ty.startswith("std::vec::Vec<") and c.block["callee"] == "std::vec::Vec::<T, A>::len"


def run(b):
    if (b.raw["kind"] != "Closure" or b.owner == b.body or not b.kind["Borrow"]
            or not any(b.events[n].get("callee") in ("std::string::String::len", "std::vec::Vec::<T, A>::len")
                       for n in b.kind["CallResult"])):
        return
    a = Body(b.d, b.d.bodies[b.owner], b.target)
    found = constructor(b, a)
    if not found or not parent(b, *found):
        return
    form, _ = found
    for f, c, ids, hit in attest(b, a):
        i, w, move, end = ids
        active = [j for j in (i, end) if not b.rows[j]["rule"] and not b.reasons[j]]
        if active and receipt(b, form, f, c, ids, hit):
            b.record(active, [hit], "shared capture lent to len until its normal return",
                     capture=f.binding, via=[w, move, c.result, *[j for j in (i, end) if j not in active]])
