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


def central(b, key, m, line, event):
    """The observed dot, header and drawing must agree on this one column."""
    if (not m.hit or m.role != "dot" or m.lane or m.line != line or m.end != line
            or m.binding != key or m.endpoints != (m.handle, None)
            or m.column != key.name or m.symbols != (key.name, "")
            or b.d.columns.get(m.handle) != key.name or b.binding(m, m.handle) != key):
        return False
    elem = only(e for e in b.d.panel.iter() if e.get("data-rv-id") == m.id)
    return (elem is not None and elem.get("data-rv-kind") == "dot"
            and elem.get("data-rv-event") == event and elem.get("data-hash") == m.handle
            and elem.get("data-rv-line-end") is None
            and b.d.physical.get(int(elem.get("data-rv-line", -1))) == line
            and float(elem.get("cx", "nan")) == b.d.axes.get(m.handle))


def shared(b, m, proof):
    """A qualified limit may accompany the acquisition only if both
    retirements share one lexical end. Reconstruct the selected payload,
    mutable borrow and frozen view independently of the tooltip proof."""
    from rv3_transfers import payload
    row, branch, _, failure, success = proof
    key = m.binding
    if not key or key.body != b.body or m.lane:
        return False
    place = dict(local=key.local, projection=[])
    issue = only(j for n in b.kind["Assignment"]
                 if (v := identity(b, n)) and v[2][5] == branch and v[3] == key.name
                 and b.events[j := v[0]]["place"] == place)
    acquire = only(n for n in b.kind["Borrow"] if b.events[n]["store"] == place)
    if issue is None or acquire is None:
        return False
    e = b.events[acquire]
    part = payload(b, acquire)
    if (e["kind"] != "Mut { kind: Default }" or e["loan"] is None or not part or part[-1]
            or e["at"] != [b.events[issue]["at"][0], b.events[issue]["at"][1] - 1]
            or b.site(issue)["span"] != b.site(acquire)["span"]
            or written_row(b, acquire) != key.line
            or not central(b, key, m, key.line, "acquire mutable_borrow static_lend")):
        return False
    last = written_row(b, failure)
    if last != written_row(b, success):
        return False
    end = only(q for q in b.d.marks if q.binding == key and q.line == last and q.role == "dot")
    if (not end or not central(b, key, end, last, "ref_go_out_of_scope") or end.handle != m.handle
            or end.words != [f"{key.name} goes out of scope.", f"{key.name} leaves scope."]):
        return False
    variant = part[2]["name"]
    name = key.name
    intro = f"In the {variant} arm, "
    for style, (verb, freeze, uses) in enumerate((
            ("now holds", f"the guard borrows {name} immutably. You can’t reassign {name} during the guard.",
             "there are no more direct uses"),
            ("gets", f"the guard’s immutable borrow prevents reassigning {name}.",
             "no more direct uses"))):
        expected = (f"{intro}{name} {verb} a mutable reference. {intro}{freeze} "
                    f"You can’t change *{name} inside the guard. "
                    f"If the guard fails on L{row}, {uses} of the current reference in {name}.")
        if m.words[style] != expected:
            return False
    return True


def valid(b, m, proof):
    if not m.lane:
        return shared(b, m, proof)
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
