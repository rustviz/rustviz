"""A value read through a raw pointer into a new named binding.

The access is to *p. A statement about copying p, or just the value
now held by the recipient, cannot witness this read.
"""
from rv3_borrows import erased, issued
from rv3_contact import access_name, anchors, on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_initializers import destination
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row
from rv3_receipts import receipt, stored


def named(b, m, label, local):
    key = m.binding
    return (key and key.body == b.body and key.local == local and key.name == m.column == label
            and m.endpoints == (m.handle, None) and m.role == "dot" and m.line == m.end
            and not m.lane and m.symbols[0].partition("@")[0] == label and not m.symbols[1]
            and b.d.by_definition.get((b.body, key.start, key.stop)) == key and anchored(b, m))


def source_pointer(b, l, n, ty):
    # A write through a raw pointer can intervene. It does not define
    # the pointer. Only trace whole-place definitions here.
    j = only(j for j in b.defs[l] if not b.events[j]["place"]["projection"])
    if j is None:
        return
    raw = b.events[j]
    p = raw.get("input")
    if (raw["k"] != "Assignment" or raw["op"] != "RawPtr" or raw["type"] != b.v[l]["ty"]
            or not p or p["projection"] != ["deref"] or not path_to(b, j, n)):
        return
    u = p["local"]
    r = only(b.defs[u])
    if r is None or not b.scratch(u) or (borrow := issued(b, r)) is None:
        return
    q, ref = b.events[borrow], b.events[r]
    mutable = raw["type"].startswith("*mut ")
    kind = "Mut { kind: Default }" if mutable else "Shared"
    want = ("&mut " if mutable else "&") + ty
    if (q["kind"] != kind or q["loan"] is None or ref["auto_ref"] or q["place"]["projection"]
            or not b.v[u]["ref"] or b.v[u]["immutable_ref"] == mutable
            or not b.v[u]["ty"] == erased(ref["type"]) == want or b.v[q["place"]["local"]]["ty"] != ty
            or not b.site(borrow) == b.site(r) == b.site(j)
            or raw["at"] != [ref["at"][0], ref["at"][1] + 1]):
        return
    loan = b.raw["loans"][q["loan"]]
    live = set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
    if (all(loan[k] == q[k] for k in ("at", "kind", "loan", "place", "store"))
            and {tuple(ref["at"]), tuple(raw["at"])} <= live):
        return borrow, r, j


def declaration(b, i, n, k, l):
    site = b.site(n)
    pat = b.v[k].get("pattern")
    if (not pat or b.site(i) != site or b.v[k]["source"] != pat
            or any(s["macros"] or s["lowering"] or s["span"] != s["callsite"] for s in (site, pat))):
        return
    a, z = site["span"]
    line = site["line"]
    h = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[10:12] == tuple(pat["span"]))
    if (not h or h[2:4] != h[8:10] or h[2:4] != (line, line)
            or not h[6] <= h[10] < h[11] < h[0] < a < z < h[1] <= h[7]
            or b.d.source[h[0]:a].split() != [b"unsafe", b"{"] or b.d.source[z:h[1]].strip() != b"}"
            or only(r for r in b.d.hir["tail"] if r[:2] == (a, z)) != (a, z, line, line)
            or b.source(n) != "*" + b.root(l) or not resolved_use(b, l, [a + 1, z], True)):
        return
    return h


def witnesses(b, i, n, k, l, decl):
    src, dst = b.root(l), b.root(k)
    a, z = b.site(n)["span"]
    for t, name in anchors(b, l):
        m = t.m
        if (name != src or not named(b, m, src, l) or not on_site(b, n, m)
                or (a + 1, z) not in b.d.tokens[m.handle] or access_name(b, n, m) != "*" + src
                or not only(h for h in b.d.hir["use"] if h[4:7] == (b.owner, m.binding.start, m.binding.stop)
                            and h[:2] == (a + 1, z) and h[-1] == src)):
            continue
        take = t.match([quote(f"This copies the value in *{src}."),
                        quote(f"This provides a copy of *{src} for {dst}.")],
                       [quote(f"Copy from *{src}."), quote(f"a copy of *{src} supplies {dst}.")])
        if (agreement(t, take) != "" or take[1:] != ([0, 2], [0, 2])
                or any(seq[1][0] for seq in t.words)):
            continue
        for u, holder in anchors(b, k):
            w = u.m
            if (holder != dst or not named(b, w, dst, k) or w.line != m.line or w.handle == m.handle
                    or not on_site(b, i, w) or not stored(b, i, w) or not destination(b, k, u, decl)):
                continue
            given = u.match(quote(f"{dst} receives a copy of *{src}."),
                            quote(f"Store a copy of *{src} in {dst}."))
            start = receipt(b, i, u, dst, None)
            if (start and agreement(u, start[0]) == "" and start[0][1:] == ([0, 1], [0, 1])
                    and agreement(u, given) == "" and given[1:] == ([1, 1], [1, 1])):
                yield [take, given]


def pointer_copy(b, i, n):
    e, w = b.events[n], b.events[i]
    k, l = w["place"]["local"], e["place"]["local"]
    ty = e["type"]
    v, pointer = b.v[k], b.v[l]
    if (b.rows[n]["rule"] or b.reasons[n] or b.body != b.owner or k == l or not b.root(l) or not b.root(k)
            or e["k"] != "Copy" or e["op"] != "Use" or e["ordinal"] or e["move_out"] or not e["copy_type"]
            or e["place"]["projection"] != ["deref"] or w["place"]["projection"]
            or w["fields"] or e["fields"] or w["auto_ref"] or w["unsize_slice"] or w["constant"]
            or w["at"] != e["at"] or w["successor"] is not None or only(b.defs[k]) != i
            or e["repr"] != dict(plain=True, glue=False) or w["repr"] != e["repr"]
            or not ty == w["type"] == v["ty"] or pointer["ty"] not in ("*mut " + ty, "*const " + ty)
            or any(x["ref"] or not x["user"] or not x["copy_type"] or x["guard_ref"] or x["needs_drop"]
                   for x in (pointer, v)) or outcomes(b, e["at"][0])):
        return
    source = source_pointer(b, l, n, ty)
    if not source:
        return
    if only(j for j in b.users[l] if b.events[j]["k"] in ("Copy", "Move")
            and written_row(b, j) == written_row(b, n) and b.events[j]["place"] == e["place"]) != n:
        return
    decl = declaration(b, i, n, k, l)
    if decl and (hits := only(witnesses(b, i, n, k, l, decl))):
        b.record([n], hits, "value copied through a raw pointer into the stated binding", via=[*source, i])
