"""Multiline guard results from the whole HIR guard and the final bool switch."""
from rv3_guard_axes import retirements
from rv3_guard_positions import identity
from rv3_observe import Body, only
from rv3_paths import written_row
from rv3_scope_exits import forced


def departure(b, key):
    from rv3_guard_ends import switches
    if not key or key.body != b.body or b.owner != b.body:
        return
    l = key.local
    v = b.v[l]
    if (not v["ref"] or v["immutable_ref"] or v["needs_drop"] or v["guard_ref"]
            or b.root(l) != key.name):
        return
    place = dict(local=l, projection=[])
    view = only(info for n in b.kind["Assignment"]
                if b.v[b.events[n]["place"]["local"]]["guard_ref"]
                and (info := identity(b, n)) and b.events[info[0]]["place"] == place)
    if not view:
        return
    issue, _, g, name = view
    if (g[6] or name != key.name or g[2] >= g[3] or not g[7] <= key.start < key.stop <= g[8]
            or any(a[4:6] == g[4:6] and a != g for a in b.d.hir["guard"])):
        return
    arms = {a[6]: a for a in b.d.hir["leg"] if a[4:6] == g[4:6]}
    if set(arms) != {0, 1} or any(a[-1] != "match" for a in arms.values()):
        return
    test = switches(b, g[:2])
    if not test or not forced(b, b.events[issue]["at"][0], test[0]):
        return
    at, targets = test
    if b.blocks[at]["invalid"]:
        return
    rejected = only(n for n in b.peers(b.blocks[at]["end"], "ReferenceBranch", place)
                    if not b.events[n]["imaginary"])
    if rejected is None or b.events[rejected]["successor"] != [targets[False], 0]:
        return
    pair = retirements(b, l, arms, targets[True], targets[False])
    if not pair:
        return
    success, failure = pair
    row = only(k for k, v in b.d.physical.items() if v == g[3])
    if not row or not written_row(b, issue) < g[3] < written_row(b, failure):
        return
    return row, g[5], rejected, failure, success


def valid(b, m, proof):
    row, branch, _, failure, _ = proof
    key = m.binding
    if (not m.hit or not key or key.body != b.body or m.role != "dot"
            or m.line != m.end or m.line != written_row(b, failure)
            or m.endpoints != (m.handle, None) or m.column != key.name
            or m.symbols != (key.name, "") or b.d.columns.get(m.handle) != key.name
            or b.binding(m, m.handle) != key or m.lane.split("/")[-1] != f"{branch}.1"):
        return False
    for style, verb in enumerate(("goes out of scope", "leaves scope")):
        limit = "no more direct uses" if style else "there are no more direct uses"
        expected = (f"If the guard fails on L{row}, {limit} of the current reference in {key.name}. "
                    f"On this path, {key.name} {verb}.")
        if m.words[style] != expected:
            return False
    return True


def inspect(d, visible):
    """Look for the failed-edge limit even when the qualifier was removed."""
    handled = set()
    candidates = {m.binding for m in d.marks if m.binding and any(
        g[4] == m.binding.body and g[7] <= m.binding.start < m.binding.stop <= g[8]
        and g[2] < g[3] for g in d.hir["guard"])}
    for key in sorted(candidates, key=lambda k:(k.body, k.local)):
        b = Body(d, d.bodies[key.body], visible)
        proof = departure(b, key)
        if not proof:
            continue
        possible = [m for m in d.marks if m.binding == key and any(
            "direct uses of the current reference in " in s or "If the guard fails on L" in s
            for s in m.words)]
        matches = [m for m in possible if valid(b, m, proof)]
        if len(possible) != 1 or not matches:
            owner = next((m for m in d.marks if m.binding == key and m.role == "dot"), None)
            for m in possible or [owner]:
                if m:
                    d.flag(m, "block guard reference limit", [key.local, *proof])
        else:
            d.stats["block guard limits"] += 1
        handled.update(m.id for m in possible)
    return handled
