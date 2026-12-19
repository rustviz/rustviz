"""An explicit loan named on the arrow into a new reference binding.

The lender's dot may describe a different operation, e.g. the last
direct use of that slot. The arrow itself must name the exact lender,
access and recipient. Check the destination's separate receipt on the
same path and the typed Ref instruction creating this loan. Credit
only the borrow.
"""
from rv3_borrows import issue_store, issued
from rv3_contact import access_name, anchors, column, indefinite, on_site, qualifier, ref_kind
from rv3_inventory import region_points
from rv3_link_initializers import destination
from rv3_link_issuance import unique_path
from rv3_link_o_boxonly import contrary
from rv3_link_payloads import agreement
from rv3_observe import LEND, only, quote
from rv3_paths import written_row


def creation(b, i):
    """One Ref assignment with a written address and a unique let binder."""
    q = b.events[i]
    src, dst = q["place"], q["store"]
    l, k = src["local"], dst["local"]
    steps = src["projection"]
    if (l == k or dst["projection"] or q["fields"] or steps not in ([], ["deref"])
            or not b.root(k) or not b.root(l)):
        return
    v, w = b.v[l], b.v[k]
    pat = w.get("pattern")
    site = b.site(i)
    if (not pat or not w["user"] or v["guard_ref"] or w["guard_ref"]
            or pat["macros"] or pat["span"] != pat["callsite"]
            or site["macros"] or site["span"] != site["callsite"]):
        return
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or only(b.peers(q["at"], LEND)) != i
            or b.events[a]["successor"] is not None or b.site(a) != site):
        return
    shared = q["kind"] == "Shared"
    ty = v["ty"]
    if steps:
        if (not v["ref"] or not ty.startswith("&") or ty.startswith("&mut ") == v["immutable_ref"]
                or not shared and v["immutable_ref"]):
            return
        ty = ty[1:] if v["immutable_ref"] else ty[5:]
    if w["ty"] != ("&" if shared else "&mut ") + ty:
        return
    if q["loan"] is None:
        if (not steps or not shared or not v["immutable_ref"]
                or any(item["at"] == q["at"] for item in b.raw["loans"])):
            return
        regions = b.raw["inferred"]
    else:
        if "activate" in b.raw["loans"][q["loan"]]:
            return
        regions = b.raw["indexed"]
    if tuple(q["at"]) not in region_points(regions.get(str(q["region"]), "")):
        return

    x, y = site["span"]
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                and list(h[10:12]) == pat["span"] and h[:2] == (x, y)
                and h[6] <= h[10] < h[11] < x < y <= h[7])
    if (not decl or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, y))
            or only(j for j in b.defs[k] if b.events[j]["place"] == dst
                    and written_row(b, j) == written_row(b, i)) != a):
        return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x < h[0] < h[1] <= y)
    if use:
        return a, l, k, decl, use


def receive(b, i, a, l, k, decl, use):
    q, w = b.events[i], b.v[k]
    kind, noun = ref_kind(w), indefinite(w)
    # A different recipient is explicitly distinguished by this arrow.
    others = {j for j in b.users[l] if b.events[j]["k"] in LEND and b.events[j]["store"] != q["store"]}
    for arrow in b.overlays[1, k]:
        m = arrow.m
        if m.role != "arrow" or m.line != m.end or not on_site(b, i, m):
            continue
        label, dst = column(b, l, m, 0), column(b, k, m, 1)
        src = access_name(b, i, m, 0)
        if (not label or not src or not dst or (label, dst) != tuple(s.partition("@")[0] for s in m.symbols)):
            continue
        key = b.binding(m, m.endpoints[0])
        if (use[5:7] != (key.start, key.stop) or use[-1] != key.name
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
            continue
        need = kind == "mutable" and not q["place"]["projection"]
        if need and not only(h for h in b.d.hir["editable"] if h[:2] == use[5:7] and h[-1]):
            continue
        reason = "requires mut on " + label
        full = dst + " receives " + noun + " to " + src + (" (" + reason + ")" if need else "") + "."
        short = src + " borrowed for " + dst + " (" + kind + (", " + reason if need else "") + ")."
        hit = arrow.match(quote(full), quote(short), context=qualifier(b, i))
        path = agreement(arrow, hit)
        if path in (None, "On this path, ") or not unique_path(b, i, m, path, distinguished=others):
            continue
        # Even a fixed Boolean has two statically checked successors.
        # Require the conditional wording on both physical receipts.
        if contrary(b, i) and not path.startswith(("When ", "In the ")):
            continue
        for t, name in anchors(b, k):
            d = t.m
            if (name != dst or d.handle != m.endpoints[1] or d.binding != b.binding(m, d.handle)
                    or not destination(b, k, t, decl) or not on_site(b, a, d)
                    or not unique_path(b, i, d, path, distinguished=others)):
                continue
            got = t.match(quote(dst + " now holds " + noun + "."), quote(dst + " gets " + noun + "."),
                          context=qualifier(b, a))
            if agreement(t, got) == path:
                b.record([i], [hit, got], "explicit borrow on arrow and recipient", via=[a])
                return


def run(b):
    for i in b.kind["Borrow"]:
        if not b.rows[i]["rule"] and not b.reasons[i] and (case := creation(b, i)):
            receive(b, i, *case)
