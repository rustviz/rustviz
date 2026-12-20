"""A direct return *after* a successful guard. The guard view is earlier."""
from rv3_borrows import erased
from rv3_contact import access_name, on_site
from rv3_cut_text import phrase
from rv3_cut_guards import occurrence, selected
from rv3_link_guard_slots import view_pair
from rv3_observe import only
from rv3_paths import written_row
from rv3_transfers import using, noncopy


def returned(b, n, proof):
    """The selected payload moves to a binding and then to _0.
    Both the direct return and the successful edge must be explicit.
    Never infer success from a branch's textual order or the value 1.
    """
    (_, i, *ends), hits, via = proof
    t = b.by_target[hits[0][0]]
    m = t.m
    q = view_pair(b, n)
    if not q or len(ends) != 2 or q[0] != i or not selected(b, n, q, ends, t):
        return
    _, a, g, name, put, read = q
    if len([u for u in b.d.hir["guard"] if u[4:6] == g[4:6]]) != 1:
        return
    s = b.events[put]["place"]
    l = s["local"]
    if (s["projection"] or b.defs[l] != [put] or access_name(b, put, m) != name
            or b.events[read]["k"] != "Move" or not noncopy(b.events[read])):
        return
    bb, p = b.events[put]["at"]
    last = only(k for k in ends if b.events[k]["successor"] == [bb, p-1])
    if last is None:
        return
    fail = b.events[only(k for k in ends if k != last)]
    split = b.blocks[fail["at"][0]]
    if (fail["at"] != split["end"] or not split.get("tested") or not split.get("switch")
            or set(map(tuple, split["targets"])) != {(bb, 0), tuple(fail["successor"])}
            or fail["successor"][0] == bb or split["targets"] != split["checked_targets"]
            or not g[0] <= b.site(ends[0])["callsite"][0] <= g[1]):
        return
    j = only(b.peers([bb,p+1], "Assignment", dict(local=0, projection=[])))
    u = j is not None and using(b, j)
    if (j is None or u is None or b.events[u]["place"] != s or b.events[u]["k"] != "Move"
            or not noncopy(b.events[u]) or not b.reaches(put, u) or b.events[j]["op"] != "Use"
            or b.events[j]["successor"] is not None or b.events[j]["unsize_slice"]
            or b.events[u]["fields"] or b.events[j]["fields"]
            or b.v[0]["copy_type"] or b.v[l]["copy_type"]
            or b.events[u]["type"] != b.events[j]["type"]
            or erased(b.events[j]["type"]) != b.v[l]["ty"] or b.v[l]["ty"] != b.v[0]["ty"]):
        return
    start, stop = b.site(j)["callsite"]
    arm = b.d.legs.get((b.owner, f"{g[5]}.{g[6]}"))
    if (not arm or not occurrence(b, (start, stop), b.site(n)["span"], name, m)
            or b.site(j)["span"] != [start, stop] or b.site(j) != b.site(u) or b.site(j)["macros"] or b.source(j) != name or not only(
            r for r in b.d.hir["return"] if r == arm[:4] and r[0] < start < stop == r[1])):
        return
    skip = only(b.peers([bb,p+2], "DropSite", s))
    if skip is None:
        return
    drop = b.events[skip]
    # Scope ends at the normal continuation of the skipped drop.
    # The guard-success arrival must have moved this entire binding.
    arrival = only(drop["arrivals"])
    point = drop["normal"]
    if (drop["at"] != b.blocks[bb]["end"] or drop["drop_live"] or drop["replace"]
            or not drop["tracked"] or drop["drop_origins"] or b.site(skip) != b.site(j)
            or s not in drop["absent"] or drop["initialized"] or not arrival
            or arrival["via"] != [fail["at"][0], bb] or not arrival["absent"]
            or any(arrival[x] for x in ("any", "whole", "parts", "root"))
            or not point or point[1] != 0 or point not in b.blocks[bb]["checked_targets"]
            or b.pred.get(tuple(point)) != {tuple(drop["at"])}):
        return
    exit_block = b.blocks[point[0]]
    k = only(b.peers(point, "ScopeEnd", s))
    if (k is None or b.site(k).get("ends_slot") != l or b.site(k)["span"] != [start, stop]
            or b.site(k)["callsite"] != b.site(k)["span"] or b.site(k)["macros"]
            or exit_block["cleanup"] or not exit_block["real"] or not exit_block["checked"]
            or not on_site(b, k, m) or written_row(b, k) != m.line):
        return
    cue = "If the guard succeeds, "
    detail = f"move from {name} to the return value."
    arrow = only(v for v in b.lines[m.line] if v.m.role == "arrow" and v.m.symbols == (name, "caller")
                and v.m.endpoints == (m.handle, None) and v.m.hit and v.m.line == v.m.end
                and access_name(b, u, v.m, 0) == name and on_site(b, u, v.m)
                and on_site(b, j, v.m) and v.m.lane == m.lane)
    if not arrow:
        return
    transfer = phrase(arrow, [detail], [detail], cue=cue)
    release = phrase(t, [f"{name} goes out of scope."], [f"{name} leaves scope."], cue=cue, whole=False)
    moved = phrase(t, [f"{name}’s resource has moved.", "You can’t use " + name + "."],
                   [f"{name} moved.", "Unusable."], cue=cue, whole=False)
    if not transfer or not moved or not release:
        return
    evidence = [n, i, *ends, *via, skip]
    if not b.reasons[j] and not b.reasons[u]:
        b.record([u, j], [transfer, moved], "named place returned to caller", via=evidence)
    if not b.reasons[k]:
        b.record([k], [release], "lexical end on each arrival", via=[*evidence, u, j])
