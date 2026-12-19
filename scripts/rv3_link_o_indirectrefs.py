"""Named reference initializers through built-in indirection.

Unwrap exactly the MIR dereferences, stopping at each named field.
The same resolved source use must supply the initializer and the
visible arrow. A bare variable can feed a compiler-inserted Ref,
which is different from copying or moving the original reference.
"""
from rv3_borrows import issue_store, issued
from rv3_contact import access_name, anchors, column, indefinite, on_site, qualifier, ref_kind, resolved_use
from rv3_inventory import region_points
from rv3_link_initializers import destination
from rv3_link_issuance import unique_path
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_observe import LEND, only, quote
from rv3_paths import outcomes, written_row


def initializer(b, i):
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    v, w = b.v[l], b.v[k]
    s = b.site(i)
    pat = w.get("pattern")
    bb = b.blocks[q["at"][0]]
    if (l == k or q["place"]["projection"][:1] != ["deref"] or q["store"]["projection"]
            or not b.root(l) or not b.root(k) or v["guard_ref"] or w["guard_ref"]
            or not w["user"] or not pat or pat["macros"] or pat["span"] != pat["callsite"]
            or s["macros"] or s["lowering"] or s["span"] != s["callsite"]
            or not bb["real"] or bb["cleanup"] or b.rows[i]["lane"] != "normal"):
        return
    a = issue_store(b, i)
    debug = only(d for d in w.get("names", ()) if d["place"] == q["store"])
    if (a is None or issued(b, a) != i or only(b.peers(q["at"], LEND)) != i
            or b.events[a]["successor"] is not None or b.site(a) != s
            or not debug or debug["source"] != w["source"] or debug["name"] != b.root(k)
            or only(j for j in b.defs[k] if b.events[j]["place"] == q["store"]
                    and written_row(b, j) == written_row(b, i)) != a):
        return
    if q["loan"] is None:
        if (q["kind"] != "Shared" or not v["immutable_ref"]
                or any(item["at"] == q["at"] for item in b.raw["loans"])):
            return
        regions = b.raw["inferred"]
    else:
        if "activate" in b.raw["loans"][q["loan"]]:
            return
        regions = b.raw["indexed"]
    if tuple(q["at"]) not in region_points(regions.get(str(q["region"]), "")):
        return
    x, z = s["span"]
    start, stop = pat["span"]
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == (x, z)
                and h[10:12] == (start, stop) and h[6] <= start < stop < x < z <= h[7])
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x <= h[0] < h[1] <= z)
    if (not decl or not use or not resolved_use(b, l, list(use[:2]), True)
            or not only(h for h in b.d.hir["let"] if h[:4] == decl[6:10] and h[4:6] == (start, stop))):
        return
    return a, l, k, decl, use


def access(b, i, a, l, k, use):
    q, v, w = b.events[i], b.v[l], b.v[k]
    shared = q["kind"] == "Shared"
    path = q["place"]["projection"]
    count = len(path) - len(q["fields"])
    ty = v["ty"]
    if (count <= 0 or path[:count] != ["deref"] * count or v["ref"] != ty.startswith("&")
            or v["ref"] and (v["immutable_ref"] == ty.startswith("&mut ") or v["copy_type"] != v["immutable_ref"])):
        return
    boxed = False
    for _ in range(count):
        if ty.startswith("&mut "):
            ty = ty[5:]
        elif shared and ty.startswith("&"):
            ty = ty[1:]
        elif ty.startswith("std::boxed::Box<") and ty.endswith(">"):
            ty = ty[len("std::boxed::Box<"):-1]
            boxed = True
        else:
            return
    x, z = b.site(i)["span"]
    if b.events[a]["auto_ref"]:
        if (use[:2] != (x, z) or path != ["deref"] or not v["ref"]
                or any(h[4] == b.owner and h[:2] == (x, z) for h in b.d.hir["address"])):
            return
        form = "implicit reborrow"
    else:
        # The one-hop written reborrow through &T or &mut T belongs
        # to the existing explicit-initializer reader.
        if not boxed and count < 2:
            return
        if not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, z)):
            return
        stars = 0 if q["fields"] else count
        if b"".join(b.d.source[x:use[0]].split()) != (b"&" if shared else b"&mut") + b"*" * stars:
            return
        form = "borrow through Box" if boxed else "explicit reborrow"
    if not q["fields"]:
        if use[1] == z and ty and w["ty"] == ("&" if shared else "&mut ") + ty:
            return form
        return
    step, name = only(path[count:]), only(q["fields"])
    if (not boxed or not name or not isinstance(step, dict) or set(step) != {"field"}
            or step["field"] < 0 or name.isdecimal() and int(name) != step["field"]
            or not only(h for h in b.d.hir["field"] if h[4] == b.owner and h[6:8] == use[:2]
                        and h[:2] == (use[0], z) and str(h[-1]) == name)):
        return
    # Without a BorrowIndex also verify the ordinal against rustc's
    # field list on an aggregate of this exact type.
    if q["loan"] is None:
        forms = {tuple(e["aggregate"]["fields"]) for body in b.d.bodies.values() for e in body["events"]
                 if (e.get("aggregate") or {}).get("kind") == "struct" and e["type"] == ty}
        fields = only(forms)
        if not fields or step["field"] >= len(fields) or fields[step["field"]] != name:
            return
    return "field borrow through Box"


def receipts(b, i, a, l, k, decl, use):
    q, w = b.events[i], b.v[k]
    noun, kind = indefinite(w), ref_kind(w)
    conditional = bool(outcomes(b, q["at"][0]))
    others = {n for n in b.users[l] if b.events[n]["k"] in LEND and b.events[n]["store"] != q["store"]}
    for t in b.overlays[1, k]:
        m = t.m
        if m.role != "arrow" or m.lane or m.line != m.end or t not in b.overlays[0, l] or not on_site(b, i, m):
            continue
        source, dest = (b.binding(m, h) for h in m.endpoints)
        left, right = column(b, l, m, 0), column(b, k, m, 1)
        start, stop = m.endpoints
        key = binding(b, dest, k)
        if (not left or not right or (left, right) != tuple(s.partition("@")[0] for s in m.symbols)
                or not key or key[5] != ("ref" if w["immutable_ref"] else "mutref")
                or not binding(b, source, l) or use[5:7] != (source.start, source.stop) or use[-1] != source.name
                or source not in b.d.declared[start] or dest not in b.d.declared[stop]
                or use[:2] not in b.d.tokens[start] or (dest.start, dest.stop) not in b.d.tokens[stop]
                or not (src := access_name(b, i, m, 0))):
            continue
        if (kind == "mutable" and not b.v[l]["ref"]
                and not only(z for z in b.d.hir["editable"] if z[:2] == use[5:7] and z[-1])):
            continue
        take = t.match(quote(f"{right} receives {noun} to {src}."),
                       quote(f"{src} borrowed for {right} ({kind})."), context=qualifier(b, i))
        path = agreement(t, take)
        if (path in (None, "On this path, ") or conditional != bool(path)
                or not unique_path(b, i, m, path, distinguished=others)):
            continue
        for dot, label in anchors(b, k):
            d = dot.m
            if (d.lane or d.handle != stop or label != right or d.binding != dest or not destination(b, k, dot, decl)
                    or not on_site(b, a, d) or not unique_path(b, i, d, path, distinguished=others)):
                continue
            got = dot.match(quote(f"{right} now holds {noun}."), quote(f"{right} gets {noun}."),
                            context=qualifier(b, a))
            if agreement(dot, got) == path:
                yield [take, got]


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (data := initializer(b, i)):
            continue
        a, l, k, _, use = data
        form = access(b, i, a, l, k, use)
        if form and (hits := only(receipts(b, i, *data))):
            b.record([i], hits, form + " into a named reference", via=[a])
