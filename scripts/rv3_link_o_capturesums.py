"""The method loan on a moved Vec ends on the later iterator sum.

Check both the original indexed loan and the implicit slice reborrow.
Follow the exact iterator output into sum, independently of the Vec's
eventual destruction with the closure.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased
from rv3_boundaries import edges
from rv3_calls import call
from rv3_link_call_ends import continuous
from rv3_link_captured import construction
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_o_captureremnants import creator, exact
from rv3_link_o_innercaptures import finish, single
from rv3_link_o_innerloans import inner_ref, slot, source
from rv3_observe import only
from rv3_paths import outcomes
from rv3_transfers import noncopy


def iterator(b, i, w, ty):
    cv = single(b, i, w)
    if (not cv or cv.block["call_source"] != "OverloadedOperator" or cv.target() != "iter"
            or cv.block["callee"] != "std::ops::Deref::deref" or b.events[w]["auto_ref"]):
        return
    e = b.events[cv.result]
    l = e["place"]["local"]
    view = "&[" + ty + "]"
    if (e["place"]["projection"] or not b.scratch(l) or only(b.defs[l]) != cv.result
            or erased(e["type"]) != view or b.v[l]["ty"] != view or not b.v[l]["immutable_ref"]):
        return
    j = sole(b, cv.result, {"Borrow"})
    if j is None:
        return
    q = b.events[j]
    a = reference(b, j)
    if (a is None or q["kind"] != "Shared" or q["loan"] is not None or q["fields"]
            or not b.events[a]["auto_ref"] or q["at"] != e["successor"]
            or q["place"] != dict(local=l, projection=["deref"]) or not b.reaches(cv.result, j)
            or erased(b.events[a]["type"]) != view or b.site(j) != b.site(i)
            or not (c := single(b, j, a)) or c.block["call_source"] != "Normal"
            or c.written != cv.written or c.site != cv.site or c.function != "iter"
            or c.block["callee"] != "core::slice::<impl [T]>::iter"):
        return
    return j, c, [w, cv.args[1], cv.result, j, a, c.args[1], c.result]


def summed(b, c, ty):
    first = b.events[c.result]
    p = first["place"]
    l = p["local"]
    if (p["projection"] or not b.scratch(l) or only(b.defs[l]) != c.result or b.v[l]["copy_type"]
            or b.v[l]["ty"] != "std::slice::Iter<'_, " + ty + ">" or erased(first["type"]) != b.v[l]["ty"]):
        return
    m = sole(b, c.result, {"Move"})
    total = call(b, m) if m is not None else None
    if (not total or not noncopy(b.events[m]) or b.events[m]["place"] != p or b.definition(m) != c.result
            or b.events[m]["type"] != first["type"] or total.args != {1: m}
            or not total.argument(0) or total.argument(0)[:2] != c.written[:2]
            or total.written[-2:] != (1, "method") or total.target() != "sum" or total.function != "sum"
            or total.site["span"] != total.site["callsite"] or total.site["macros"] or total.site["lowering"]
            or not total.block["method"] or total.block["arguments"] != [c.site]
            or total.block["call_source"] != "Normal" or total.block["callee"] != "std::iter::Iterator::sum"):
        return
    e = b.events[total.result]
    bb = total.block
    target = e["place"]["local"]
    pat = b.v[target].get("pattern")
    if (not bb["real"] or bb["cleanup"] or not bb["checked"] or bb["targets"] != bb["checked_targets"]
            or first["successor"] != [e["at"][0], 0] or bb["end"] != e["at"] or not e["successor"]
            or edges(b, e["at"]) != [tuple(e["successor"])] or outcomes(b, e["at"][0])
            or e["place"]["projection"] or e["type"] != ty or b.v[target]["ty"] != ty
            or not b.v[target]["user"] or not pat or only(b.defs[target]) != total.result
            or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                        and h[:2] == total.written[:2] and list(h[10:12]) == pat["span"])):
        return
    return total


def proof(b, built, i):
    q = b.events[i]
    data = slot(b, built, i)
    if (not data or data[1] or q["kind"] != "Shared" or q["loan"] is None or not same_loan(b, q)
            or outcomes(b, q["at"][0]) or not (src := source(b, i, *data))):
        return
    f = data[0]
    if (f.through or f.by_ref or not noncopy(f.parent.events[f.operand])
            or not f.ty.startswith("std::vec::Vec<") or not f.ty.endswith(">")):
        return
    ty = f.ty[len("std::vec::Vec<"):-1]
    w = inner_ref(b, i, f)
    if w is None or reference(b, i) != w or not (it := iterator(b, i, w, ty)):
        return
    j, c, via = it
    if not (total := summed(b, c, ty)):
        return
    n = only(k for k in b.kind["LoanEnd"] if edge_matches(b, i, k))
    cut = finish(b, j, total)
    r = b.events[total.result]
    if (cut is None or n is None or b.events[n]["at"] != r["at"] or not continuous(b, i, n)
            or b.events[n]["successor"] != r["successor"] or b.events[j]["region"] == q["region"]):
        return
    return f, src, [i, n], [*via, total.args[1], total.result, cut]


def matches(b, f, src, ids, via):
    name, use, handle = src
    if use[:2] not in b.d.tokens[handle]:
        return
    actor = "the captured " + name
    stem = "the immutable borrow of " + actor + " ends"
    cue = "Inside the closure, "
    ex = [(cue, f"iter borrows {actor} immutably."), (cue, stem + " when sum returns.")]
    br = [(cue, f"immutable borrow of {actor} for iter."), (cue, stem + " on return from sum.")]
    for t in f.parent.participants[f.binding.local]:
        if t.m.handle == handle and exact(b, f, t, ids + via, name) and t.words == [ex, br]:
            yield t.target, [0, 2], [0, 2]


def run(b):
    if (b.raw["kind"] != "Closure" or b.v[1]["ref"] or not b.kind["Borrow"]
            or not (built := construction(b)) or not creator(b, built)):
        return
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (data := proof(b, built, i)):
            continue
        f, src, ids, via = data
        if b.rows[ids[1]]["rule"] or b.reasons[ids[1]]:
            continue
        if hit := only(matches(b, *data)):
            b.record(ids, [hit], "captured vector loan ends on the consuming sum",
                     via=via, capture=f.binding)
