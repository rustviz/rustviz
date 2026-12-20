"""len on a shared str field copied into a closure.

The captured reference and its later reborrow have different places.
When only the root has a column, require the full field path in *both*
sentences and the resolved root use at the call receiver.
"""
from rv3_borrows import edge_matches
from rv3_boundaries import edges
from rv3_link_call_ends import continuous
from rv3_link_capture_methods import resolve
from rv3_link_captured import construction
from rv3_link_issuance import reference
from rv3_link_o_captureremnants import creator, exact
from rv3_link_o_projections import binding
from rv3_observe import only
from rv3_paths import outcomes


def checked(b, i, built):
    result = resolve(b, i, built)
    if not result:
        return
    f, member, c, ids, behind = result
    a, key = f.parent, f.binding
    op = a.events[f.operand]
    issue, w, m, end = ids
    q, e, ret = b.events[i], b.events[end], b.events[c.result]
    if (not member or not behind or f.by_ref or f.through or not f.immutable or f.ty != "&str"
            or op["k"] != "Copy" or op["move_out"] or not op["copy_type"]
            or op["fields"] != [member] or not binding(a, key, key.local)
            or q["place"] != dict(local=1, projection=f.place["projection"] + ["deref"])
            or issue != i or q["kind"] != "Shared" or q["loan"] is not None
            or reference(b, i) != w or b.site(i) != b.site(w) or b.events[m]["place"] != q["store"]
            or not edge_matches(b, i, end) or not continuous(b, i, end)
            or e["imaginary"] or e["issue"] != q["at"] or e["region"] != q["region"]
            or e["place"] != q["place"] or outcomes(b, e["at"][0]) or outcomes(b, q["at"][0])
            or c.block["callee"] != "core::str::<impl str>::len" or c.function != "len"
            or ret["type"] != "usize" or ret["place"] != dict(local=0, projection=[])
            or c.args != {1: m} or c.block["end"] != e["at"] or not c.block["checked"]
            or not c.block["real"] or c.block["cleanup"] or c.block["targets"] != c.block["checked_targets"]
            or ret["successor"] != e["successor"] or edges(b, e["at"]) != [tuple(ret["successor"])]):
        return
    label = key.name + "." + member
    if (b.source(i) != label or any(col == label and b.d.chosen.get(h) == key
                                    for h, col in b.d.columns.items())):
        return
    return f, label, [i, end], [w, m, c.result]


def readings(b, f, label, ids):
    a, key = f.parent, f.binding
    use = only(h for h in b.d.hir["use"] if h[4] == a.body and h[5:7] == (key.start, key.stop)
               and h[0] == b.site(ids[0])["span"][0] and h[-1] == key.name)
    if not use:
        return
    subject = "the value behind the captured " + label
    cue = "Inside the closure, "
    ends = "the immutable borrow of " + subject + " ends"
    explain = [(cue, f"len borrows {subject} immutably."), (cue, ends + " when len returns.")]
    brief = [(cue, f"immutable borrow of {subject} for len."), (cue, ends + " on return from len.")]
    for t in a.participants[key.local]:
        if (exact(b, f, t, ids, key.name) and use[:2] in b.d.tokens[t.m.handle]
                and t.words == [explain, brief]):
            yield t.target, [0, 2], [0, 2]


def run(b):
    if (b.raw["kind"] != "Closure" or not b.v[1]["immutable_ref"] or not b.kind["Borrow"]
            or b.v[0]["ty"] != "usize" or not (built := construction(b)) or not creator(b, built)):
        return
    for i in b.kind["Borrow"]:
        if b.events[i]["place"]["local"] != 1 or not (data := checked(b, i, built)):
            continue
        f, label, ids, via = data
        if any(b.rows[j]["rule"] or b.reasons[j] for j in ids):
            continue
        if hit := only(readings(b, f, label, [*ids, *via])):
            b.record(ids, [hit], "reborrow behind a copied reference field in the closure",
                     capture=f.binding, via=via)
