"""Move a selected field into its binding only on guard success.

An unqualified move on the common column would be ambiguous. Require a
success clause on the scrutinee's exact arm as well as the arrow and
destination receipt for that one projection and token.
"""
from rv3_borrows import erased, issue_store
from rv3_contact import action, anchors, column, qualifier, resolved_use
from rv3_link_branch_products import record
from rv3_link_call_ends import continuous
from rv3_link_payloads import agreement, receiving
from rv3_link_updates import dot
from rv3_link_variants import report, selected
from rv3_literals import pattern_row
from rv3_observe import READS, only, quote
from rv3_transfers import noncopy


SUCCESS = "If the guard succeeds, "
COMMON = "On this path, "


def decision(b, h):
    """The actual operand is the result of the guard, including a nested match."""
    g = h.guard
    k, dest = h.test[2:4]
    block = b.blocks[k]
    r = only(b.peers(block["end"], READS))
    if (r is None or block["switch"] != [["0", b.events[h.failed]["successor"][0]]]
            or block["otherwise"] != dest
            or block["targets"] != [b.events[h.failed]["successor"], [dest, 0]]):
        return
    e = b.events[r]
    p = e["place"]
    if (e["op"] != "SwitchInt" or e["ordinal"] or not e["copy_type"] or e["type"] != "bool"
            or p != block["tested"] or p["projection"] or b.site(r)["span"] != list(g[:2])):
        return
    writers = b.defs[p["local"]]
    if not writers:
        return
    for j in writers:
        a, z = b.site(j)["span"]
        if (b.events[j]["type"] != "bool" or b.events[j]["place"] != p or not g[0] <= a < z <= g[1]
                or b.site(j)["macros"] or b.rows[j]["lane"] != "normal"):
            return
    if len(writers) == 1:
        if not b.reaches(writers[0], r) or b.site(writers[0])["span"] != list(g[:2]):
            return
    else:
        starts = [b.events[j]["at"][0] for j in writers]
        if (len(set(starts)) != len(writers) or set(starts) != {pt[0] for pt in b.pred[k, 0]}
                or any(b.blocks[t]["targets"] != [[k, 0]] or b.blocks[t]["checked_targets"] != [[k, 0]]
                       or not b.blocks[t]["checked"] for t in starts)):
            return
    return [r, *writers]


def transfer(b, h):
    i, n, g = h.write, h.read, h.guard
    w, e, ref = (b.events[j] for j in (i, n, h.issue))
    p = e["place"]
    s = b.site(n)
    k = issue_store(b, h.issue)
    if (k is None or not noncopy(e) or len(e["move_out"]) != 1 or not p["projection"]
            or w["repr"] != e["repr"] or not e["repr"]["glue"] or w["fields"]
            or w["type"] != e["type"] or w["auto_ref"] or w["unsize_slice"] or w["successor"]
            or w["ignored_let"] or w["unit"] or w["aggregate"] or w["input"] or w["operator"]
            or b.defs[h.local] != [i] or ref["fields"] != e["fields"]
            or b.defs[ref["store"]["local"]] != [k] or not continuous(b, h.issue, h.passed)
            or not continuous(b, h.issue, h.failed) or s["lowering"]
            or any(b.site(j) != s for j in (i, h.view, h.issue, k))
            or g[2:4] != g[9:11] or g[2:4] != (s["line"], s["line"])
            or any(b.rows[j]["lane"] != "normal" for j in (i, n, h.view, h.issue, k, h.passed, h.failed))):
        return
    store = b.events[k]
    switch = decision(b, h)
    if (not switch or store["auto_ref"] or store["fields"] or store["unsize_slice"]
            or store["repr"] != dict(glue=False, plain=False) or erased(store["type"]) != "&"+e["type"]):
        return
    data = receiving(b, i, n)
    if not data:
        return
    token, area, v = data
    if (area != g[7:9] or token[:2] != tuple(s["span"]) or token[4:6] != (h.name, "value")
            or v["ref"] or v["arg"] or not v["needs_drop"] or v["source"] != s
            or v["pattern"]["lowering"] or v["pattern"]["span"] != v["pattern"]["callsite"]
            or b.source(n) != h.name or not only(r for r in b.d.hir["definition"]
                if r[4] == b.owner and r[:2] == token[:2] and r[-1] == h.name)
            or only(j for j in b.kind["Move"] if b.events[j]["place"] == p
                    and b.site(j)["line"] == s["line"]) != n):
        return
    l = p["local"]
    name = b.root(l)
    leg = b.d.legs[b.owner, f"{g[5]}.{g[6]}"]
    use = only(r for r in b.d.hir["use"] if r[4] == b.owner and r[-1] == name
               and leg[4] <= r[0] < r[1] <= g[7])
    src = b.d.source
    if (name and use and resolved_use(b, l, list(use[:2]), True)
            and src[leg[4]:use[0]].strip() == b"match" and src[use[1]:g[7]].strip() == b"{"
            and src[slice(*use[:2])].decode() == name):
        return use, [h.view, h.issue, k, h.passed, h.failed, *switch]


def occurrence(t, full, brief):
    hits = []
    for seq, phrases in zip(t.words, (full, brief), strict=True):
        start = only(i for i in range(len(seq)) if seq[i:i+len(phrases)] == phrases)
        if start is None:
            return
        hits.append([start, len(phrases)])
    return (t.target, *hits)


def loss(t, root, src):
    effect = f"moving {src} out means you can’t use {root} as a whole."
    moved = f"{src} moved out."
    denial = ("", f"You can’t use {root} as a whole.")
    direct = occurrence(t, [(SUCCESS, effect)], [(SUCCESS, moved), denial])
    # The success heading can instead cover a single adjacent release
    # and move. The exact release is then part of both citations.
    release = f"the immutable borrow of {src} ends"
    shared = occurrence(t, [(SUCCESS, release+" here."), ("", "M"+effect[1:])],
                        [(SUCCESS, release+"."), ("", "T"+moved[1:]), denial])
    return only(hit for hit in (direct, shared) if hit)


def receipts(b, h, use, on_attempt):
    n, i, dst = h.read, h.write, h.name
    l = b.events[n]["place"]["local"]
    for a in b.overlays[1, h.local]:
        m = a.m
        if (m.role != "arrow" or m.lane or m.end != m.line or not pattern_row(b, n, m)
                or column(b, h.local, m, 1) != dst):
            continue
        owner = b.binding(m, m.endpoints[0])
        if not owner or (owner.start, owner.stop) != use[5:7]:
            continue
        info = selected(b, n, owner)
        if not info or not info[2]:
            continue
        prefix, desc, via = info
        origin = column(b, l, m, 0, field=bool(prefix))
        if (not origin or m.symbols != (origin, dst)
                or prefix and origin != b.root(l)+"."+b.d.members[owner][prefix]):
            continue
        src = desc+origin
        words = quote(f"move from {src} to {dst}.")
        arrow = a.match(words, words, context=qualifier(b, n))
        if agreement(a, arrow) != COMMON or any(len(seq) != 1 for seq in action(b, a, b.binding(m, m.endpoints[1])).words):
            continue
        for d, name in anchors(b, h.local):
            r = d.m
            if (name != dst or r.lane or r.handle != m.endpoints[1] or not dot(b, i, r)
                    or r.binding != b.binding(m, r.handle)
                    or [r.binding.start, r.binding.stop] != b.site(i)["span"]):
                continue
            received = report(b, n, d, dst, src, None)
            if agreement(d, received) != COMMON:
                continue
            for t, root in anchors(b, l):
                q = t.m
                if (q.binding != owner or not q.lane or q.line != q.end or q.line != m.line
                        or q.endpoints != (q.handle, None) or not pattern_row(b, n, q)
                        or not on_attempt(b, h.guard, q) or root != b.root(l)
                        or (q.handle == m.endpoints[0]) == bool(prefix)):
                    continue
                if hit := loss(t, root, src):
                    yield [arrow, received, hit], via


def guarded_moves(b):
    if not b.kind["GuardView"]:
        return
    try:
        from rv3_guard_positions import on_attempt
        from rv3_guard_transfers import handovers
    except ModuleNotFoundError as error:
        if error.name not in ("rv3_guard_positions", "rv3_guard_transfers"):
            raise
        return
    for h in handovers(b):
        if data := transfer(b, h):
            use, via = data
            if proof := only(receipts(b, h, use, on_attempt)):
                refs, selected_by = proof
                record(b, [h.write, h.read], refs, "move selected field after the guard releases it", via + selected_by)
