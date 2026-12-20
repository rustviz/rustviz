"""Reads and writes at built-in array and slice subscripts."""
import re

from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import anchors, column, on_site, qualifier, resolved_use
from rv3_link_builtin import checked, direct
from rv3_link_initializers import destination
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import using
from rv3_writes import written


def selected(b, n, span):
    """Match the actual chain of Index projections in source order.
    Each bound must have the right receiver, extent and normal edge.
    """
    e = b.events[n]
    p = e["place"]
    l, projections = p["local"], p["projection"]
    v = b.v[l]
    if (not b.root(l) or e["fields"] or v["guard_ref"] or not projections
            or (projections[0] == "deref") != v["ref"]):
        return
    ty = v["ty"]
    if v["ref"]:
        prefix = "&" if v["immutable_ref"] else "&mut "
        if not ty.startswith(prefix):
            return
        ty = ty[len(prefix):]
        projections = projections[1:]
    if not projections or b.events[n]["at"][1] != 0:
        return
    steps = []
    for expr in reversed(projections):
        if not isinstance(expr, dict) or set(expr) != {"index"}:
            return
        op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "index"
                  and h[:2] == span and h[2] == h[3] == written_row(b, n))
        if not op or not op[0] == op[6] < op[7] < op[10] < op[11] < op[1]:
            return
        span = op[6:8]
        steps.append((op, expr["index"]))
    if not resolved_use(b, l, list(span), True):
        return
    sizes = []
    for _ in steps:
        layout = re.fullmatch(r"\[(.+); ([0-9]+)\]", ty)
        if layout:
            ty = layout[1]
            sizes.append(int(layout[2]))
        elif not sizes and v["ref"] and ty.startswith("[") and ty.endswith("]"):
            ty = ty[1:-1]
            sizes.append(None)
        else:
            return
    if ty != erased(e["type"]):
        return
    entry = None
    for (op, idx), size in zip(steps, reversed(sizes), strict=True):
        key = checked(b, n, op, idx, size, base=l, entry=entry, variable=True)
        if key is None:
            return
        entry = b.events[key]["at"][0]
    return l, len(steps)


def element(b, l, depth, name):
    return "the indexed element of " * depth + ("*" if b.v[l]["ref"] else "") + name


def read(b, n):
    q = b.events[n]
    if (q["op"] != "Use" or not q["copy_type"] or q["move_out"] or q["repr"]["glue"]
            or not q["place"]["projection"] or not direct(b, n, b.site(n)["span"])):
        return
    i = only(b.peers(q["at"], "Assignment"))
    if i is None or using(b, i) != n:
        return
    w = b.events[i]
    k = w["place"]["local"]
    v = b.v[k]
    pat = v.get("pattern")
    site = tuple(b.site(n)["span"])
    if (w["place"]["projection"] or w["fields"] or not b.root(k) or not pat or pat["macros"]
            or pat["span"] != pat["callsite"] or not v["user"] or v["guard_ref"]
            or not v["copy_type"] or v["immutable_ref"] != v["ref"]
            or not erased(w["type"]) == v["ty"] == erased(q["type"])):
        return
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == site
                and list(h[10:12]) == pat["span"] and h[9] == written_row(b, n))
    chain = selected(b, n, site)
    if not decl or not chain or only(j for j in b.defs[k] if written_row(b, j) == decl[9]) != i:
        return
    l, depth = chain
    for a in b.overlays[1, k]:
        m = a.m
        src, dst = column(b, l, m, 0), column(b, k, m, 1)
        if (not src or not dst or m.role != "arrow" or m.line != m.end or not on_site(b, n, m)
                or (src, dst) != tuple(s.partition("@")[0] for s in m.symbols)):
            continue
        subject = element(b, l, depth, src)
        what = ("the immutable reference in " if v["ref"] else "") + subject
        hit = a.match("[Cc]opy from " + quote(what + " to " + dst + "."),
                      "[Cc]opy from " + quote(subject + " to " + dst + "."), context=qualifier(b, n))
        path = agreement(a, hit)
        if path is None or path == "On this path, " and not m.lane:
            continue
        for t, name in anchors(b, k):
            if (name != dst or t.m.handle != m.endpoints[1] or not destination(b, k, t, decl)
                    or not on_site(b, i, t.m) or t.m.lane != m.lane):
                continue
            held = t.match(quote(dst + " now holds a copy of " + what + "."),
                           quote(dst + " gets a copy of " + what + "."), context=qualifier(b, i))
            if agreement(t, held) == path:
                b.record([n, i], [hit, held], "copy from checked element into binding")
                return


def supplied(b, i, rhs, t, dst, prefix):
    """Read the additional transfer arrow and receipt for a copied RHS."""
    sent = using(b, i)
    if sent is None:
        return
    stage = b.definition(sent)
    read = using(b, stage) if stage is not None else None
    if read is None or not direct(b, stage, rhs) or sole(b, stage, {"Move"}) != sent:
        return
    e, use = b.events[read], b.events[sent]
    src = e["place"]["local"]
    if (e["place"]["projection"] or not b.root(src) or not resolved_use(b, src, list(rhs), True)
            or e["k"] != "Copy" or use["k"] != "Move" or e["move_out"] or not use["move_out"]
            or not e["copy_type"] or not use["copy_type"] or not b.v[src]["copy_type"]
            or not all(b.events[j]["type"] == b.v[src]["ty"] for j in (read, stage, sent, i))):
        return
    for a in b.overlays[0, src]:
        m = a.m
        name = column(b, src, m, 0)
        if (m.role != "arrow" or not name or m.end != m.line or not on_site(b, read, m)
                or m.lane != t.m.lane or m.endpoints[1] != t.m.handle
                or column(b, t.m.binding.local, m, 1) != t.m.column
                or (name, t.m.column) != tuple(s.partition("@")[0] for s in m.symbols)):
            continue
        pair = "[Cc]opy from " + quote(name + " to " + dst + ".")
        arrow = a.match(pair, pair, context=qualifier(b, read))
        receipt = t.match(
            ["[Tt]his assignment writes a new value to " + quote(dst + "."),
             quote("T" + dst[1:] + " receives a copy of " + name + ".")],
            ["[Tt]" + quote(dst[1:] + " is written here."),
             quote("Store a copy of " + name + " in " + dst + ".")], context=qualifier(b, i))
        if agreement(a, arrow) == prefix == agreement(t, receipt):
            return [read, stage, sent], [arrow, receipt]


def write(b, i):
    w = b.events[i]
    p = w["place"]
    if (not p["projection"] or w["op"] != "Use" or w["successor"] is not None
            or w["repr"]["glue"] or w["unsize_slice"]):
        return
    edit = written(b, i)
    if not edit or edit[-1] != "assign" or not direct(b, i, edit[:2]):
        return
    chain = selected(b, i, edit[6:8])
    if not chain:
        return
    l, depth = chain
    # A second indexed store on the same base and row cannot be
    # distinguished by this destination caption.
    if any(j != i and b.events[j]["place"]["projection"] and written_row(b, j) == written_row(b, i)
           for j in b.defs[l]):
        return
    rhs = edit[10:12]
    if w["constant"] and not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == rhs):
        return
    ref = only(b.peers(w["at"], "ReferentWrite", p))
    if b.v[l]["ref"]:
        if b.v[l]["immutable_ref"] or ref is None or b.events[ref]["successor"] != w["successor"]:
            return
    elif ref is not None or not w["constant"]:
        return
    for t, name in anchors(b, l):
        m = t.m
        if m.endpoints != (m.handle, None) or not on_site(b, i, m) or m.line != m.end:
            continue
        dst = element(b, l, depth, name)
        if ref is not None:
            hit = t.match("[Tt]his assignment writes a new value to " + quote(dst + "."),
                          "[Tt]" + quote(dst[1:] + " is written here."), context=qualifier(b, i))
        else:
            hit = t.match("[Tt]" + quote(dst[1:] + " now holds the assigned value."),
                          "[Tt]" + quote(dst[1:] + " gets its value."), context=qualifier(b, i))
        path = agreement(t, hit)
        if path is None or path == "On this path, " and not m.lane:
            continue
        if w["constant"]:
            b.record([i, ref], [hit], "literal stored at a checked index")
            return
        proof = supplied(b, i, rhs, t, dst, path)
        if proof:
            keys, cites = proof
            b.record([*keys, i, ref], cites, "copy to a checked slice element")
            return


def subscripts(b):
    for n in b.kind["Copy"]:
        if not b.rows[n]["rule"] and not b.reasons[n]:
            read(b, n)
    for i in b.kind["Assignment"]:
        if not b.rows[i]["rule"] and not b.reasons[i]:
            write(b, i)
