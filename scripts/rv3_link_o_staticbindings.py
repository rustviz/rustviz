"""An address stored in a local or through a mutable argument.

The allocation and recipient have independent declarations. Check
both, even if two blocks show the same static name and share one
column. A write behind a reference needs its own ReferentWrite.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_contact import column, on_site, resolved_use
from rv3_link_branch_ends import decision
from rv3_link_o_projections import binding
from rv3_link_o_redeclarations import noted
from rv3_link_o_staticreturns import allocation, store
from rv3_observe import only, quote
from rv3_paths import check_path, outcomes
from rv3_transfers import using
from rv3_writes import written


def visible_item(b, n, body):
    """Block-local statics can even have identical qualified paths."""
    others = [item for item in b.d.static_decls if b.d.bodies[item]["name"] == body["name"]]
    if len(others) == 1:
        return True
    x, y = b.site(n)["span"]
    blocks = [(a, z) for a, z, _, _ in b.d.hir["block"] if a < x < y < z]
    if not blocks:
        return False
    a, z = min(blocks, key=lambda span: span[1] - span[0])
    return only(item for item in others for left, right in [b.d.bodies[item]["static_item"]["item"]["span"]]
                if a < left < right < z) == body["body"]


def success(b, n):
    """The normal continuation after an earlier successful assertion."""
    tests = outcomes(b, b.events[n]["at"][0])
    if not tests:
        return []
    case = only(tests)
    if not case or case[:2] != ("bool", True):
        return
    k, dest = case[2:4]
    bb = b.blocks[k]
    opposite = only(j for j, _ in bb["targets"] if j != dest)
    proof = decision(b, k, dest)
    if (opposite is None or bb["targets"] != bb["checked_targets"] or not proof or proof[0] != case
            or b.blocks[opposite].get("callee") != "core::panicking::assert_failed"
            or any(not b.blocks[j]["cleanup"] for j, _ in b.blocks[opposite]["targets"])):
        return
    site = b.site(proof[1][0])
    if (not site["macros"] or site["macros"][-1][1] != "assert_eq"
            or site["callsite"][1] >= b.site(n)["span"][0]):
        return
    return proof[1]


def recipient(b, n, ty):
    a = store(b, n, ty, b.events[n]["at"])
    if a is None or issued(b, a) != n:
        return
    w = a
    via = [a]
    if b.scratch(b.events[a]["place"]["local"]):
        j = sole(b, a, {"Borrow"})
        if j is None:
            return
        relay = b.events[j]
        w = store(b, j, ty, relay["at"])
        if (w is None or issued(b, w) != j or not b.events[a]["auto_ref"]
                or relay["place"] != dict(b.events[a]["place"], projection=["deref"])
                or relay["fields"] or relay["kind"] != "Shared" or b.site(j) != b.site(n)
                or store(b, n, ty, relay["at"]) != a):
            return
        via.extend([j, w])
    p = b.events[w]["place"]
    l = p["local"]
    if b.v[l]["user"] and b.root(l) and not b.v[l]["arg"]:
        init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == tuple(b.site(n)["span"])
                    and h[10:12] == tuple(b.v[l]["pattern"]["span"]))
        if init and b.site(w) == b.site(n) and not p["projection"]:
            return l, via, None
        return
    u = sole(b, w, {"Move"})
    if u is None or b.definition(u) != w:
        return
    move = b.events[u]
    edit = only(b.peers(move["at"], "Assignment"))
    if edit is None or using(b, edit) != u or not (h := written(b, edit)):
        return
    e = b.events[edit]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    write = only(b.peers(e["at"], "ReferentWrite", p))
    if (write is None or e["successor"] or e["op"] != "Use" or erased(e["type"]) != ty
            or not move["move_out"] or not move["copy_type"] or move["type"] != b.events[w]["type"]
            or not v["arg"] or v["ty"] != "&mut " + ty or not v["ref"] or v["immutable_ref"]
            or not b.root(l) or p["projection"] != ["deref"] or b.site(edit) != b.site(write)
            or b.site(edit) != b.site(u) or b.site(edit)["macros"] or b.site(edit)["lowering"]
            or h[-1] != "assign" or h[:2] != tuple(b.site(edit)["span"]) or h[10:12] != tuple(b.site(n)["span"])
            or b.d.source[h[6]:h[6]+1] != b"*" or not resolved_use(b, l, [h[6]+1, h[7]], True)):
        return
    for j in via:
        if b.events[j]["k"] == "Borrow" and store(b, j, ty, e["at"]) is None:
            return
    return l, [*via, u, edit, write], (h[6]+1, h[7])


def readings(b, n, l, via, use, name):
    for t in b.participants[l]:
        m = t.m
        key = m.binding
        if (not m.hit or m.role != "dot" or m.endpoints != (m.handle, None) or not binding(b, key, l)
                or m.lane or m.end != m.line or b.d.stroke_lanes.get(m.id)
                or not (label := column(b, l, m)) or key not in b.d.declared[m.handle]
                or (key.start, key.stop) not in b.d.tokens[m.handle]
                or b.v[l]["pattern"]["span"] != [key.start, key.stop]
                or not any(s.handle == m.handle and s.role == "line" and not s.lane
                           and s.line == m.line < s.end for s, _ in b.d.strokes)
                or any(not on_site(b, j, m) or not check_path(b, j, m, "") for j in [n, *via])):
            continue
        if not use:
            t, _ = noted(b, t, key)
        if (not t or any(len(seq) != (2 if use else 1) or any(p for p, _ in seq) for seq in t.words)):
            continue
        if use:
            if use not in b.d.tokens[m.handle]:
                continue
            label = "*" + label
            hit = t.match([quote("This assignment writes a new immutable reference to " + label + "."),
                           quote("This sets " + label + " to an immutable reference to " + name + ".")],
                          [quote(label + " is written here."),
                           quote(label + " gets an immutable reference to " + name + ".")])
        else:
            if key.line != m.line:
                continue
            end = " an immutable reference to the static " + name + "."
            hit = t.match(quote(label + " now holds" + end), quote(label + " gets" + end))
        if hit:
            yield hit


def run(b):
    if not b.d.static_decls or b.body != b.owner:
        return
    for n in b.kind["Borrow"]:
        q = b.events[n]
        if (b.rows[n]["rule"] or b.reasons[n] or q["kind"] != "Shared" or q["fields"]
                or q["place"]["projection"] != ["deref"] or not (root := allocation(b, n))):
            continue
        i, body = root
        if (not visible_item(b, n, body) or not only(h for h in b.d.hir["address"] if h[4] == b.owner
                and h[:2] == tuple(b.site(n)["span"]) and h[0] < b.site(i)["span"][0] < h[1] == b.site(i)["span"][1])):
            continue
        path = success(b, n)
        goal = recipient(b, n, "&" + body["vars"][0]["ty"])
        if path is None or not goal:
            continue
        l, via, use = goal
        if hit := only(readings(b, n, l, via, use, body["name"])):
            b.record([n], [hit], "address of a static stored in the named slot", via=[i, *via, *path])
